use std::{
    fs::{self, File, OpenOptions},
    io::ErrorKind,
    os::fd::AsRawFd,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, anyhow, bail};
use nix::ioctl_readwrite_buf;

use crate::protocol::{CONFIG_USAGES, REPORT_ID, REPORT_SIZE, Report, base_report};

const VENDOR_ID: u16 = 0x09da;
const HID_BUS_USB: u32 = 0x0003;
const HIDRAW_DEVICE_DIR: &str = "/sys/bus/hid/devices";

ioctl_readwrite_buf!(
    hidraw_send_feature,
    b'H',
    0x06,
    u8
);
ioctl_readwrite_buf!(
    hidraw_get_feature,
    b'H',
    0x07,
    u8
);

pub struct Device {
    file: File,
    path: PathBuf,
    product_id: u16,
}

impl Device {
    pub fn open() -> Result<Self> {
        let (path, product_id) = find_config_hidraw()?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
            .map_err(|error| {
                if error.kind() == ErrorKind::PermissionDenied {
                    anyhow!(
                        "no permission to open {}.\nInstall /etc/udev/rules.d/70-bloody-a70.rules and replug the mouse, or run with sudo.",
                        path.display()
                    )
                } else {
                    anyhow!("could not open {}: {error}", path.display())
                }
            })?;
        Ok(
            Self {
                file,
                path,
                product_id,
            },
        )
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn product_id(&self) -> u16 {
        self.product_id
    }

    fn send_feature(&self, report: &mut Report) -> Result<()> {
        debug_assert_eq!(
            report.len(),
            REPORT_SIZE
        );
        unsafe {
            hidraw_send_feature(
                self.file.as_raw_fd(),
                report.as_mut_slice(),
            )
        }
        .map_err(
            |error| {
                anyhow!(
                    "could not send HID feature report on {}: {error}",
                    self.path.display()
                )
            },
        )?;
        Ok(())
    }

    fn read_feature(&self, report: &mut Report) -> Result<()> {
        debug_assert_eq!(
            report.len(),
            REPORT_SIZE
        );
        unsafe {
            hidraw_get_feature(
                self.file.as_raw_fd(),
                report.as_mut_slice(),
            )
        }
        .map_err(
            |error| {
                anyhow!(
                    "could not read HID feature report on {}: {error}",
                    self.path.display()
                )
            },
        )?;
        Ok(())
    }

    pub fn send(&self, request: &Report) -> Result<()> {
        let mut buffer = *request;
        self.send_feature(&mut buffer)
    }

    pub fn exchange(&self, request: &Report) -> Result<Report> {
        let mut buffer = *request;
        self.send_feature(&mut buffer)?;
        let mut reply = base_report(request[1]);
        self.read_feature(&mut reply)?;
        if reply[0] != REPORT_ID || reply[1] != request[1] {
            let prefix =
                reply[..16].iter().map(|byte| format!("{byte:02x}")).collect::<Vec<_>>().join(" ");
            bail!(
                "unexpected reply to opcode 0x{:02x}: {prefix}",
                request[1]
            );
        }
        Ok(reply)
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|window| window == needle)
}

fn parse_hid_id(
    uevent: &str,
) -> Option<(
    u16,
    u16,
)> {
    let line = uevent.lines().find_map(|line| line.strip_prefix("HID_ID="))?;
    let mut parts = line.split(':');
    let bus = u32::from_str_radix(
        parts.next()?,
        16,
    )
    .ok()?;
    let vendor = u32::from_str_radix(
        parts.next()?,
        16,
    )
    .ok()?;
    let product = u32::from_str_radix(
        parts.next()?,
        16,
    )
    .ok()?;
    if parts.next().is_some() || bus != HID_BUS_USB {
        return None;
    }
    Some(
        (
            u16::try_from(vendor).ok()?,
            u16::try_from(product).ok()?,
        ),
    )
}

fn descriptor_supports_configuration(descriptor: &[u8]) -> bool {
    contains(
        descriptor,
        &[0x06, 0x32, 0xff],
    ) && contains(
        descriptor,
        &[0x85, 0x07],
    ) && contains(
        descriptor,
        &[0xb1, 0x02],
    ) && CONFIG_USAGES.iter().any(
        |usage| {
            contains(
                descriptor,
                &[0x0a, (usage & 0xff) as u8, (usage >> 8) as u8],
            )
        },
    )
}

pub fn find_config_hidraw() -> Result<(
    PathBuf,
    u16,
)> {
    let mut device_dirs = fs::read_dir(HIDRAW_DEVICE_DIR)
        .with_context(|| format!("could not list {HIDRAW_DEVICE_DIR}"))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect::<Vec<_>>();
    device_dirs.sort();

    for device_dir in device_dirs {
        let Ok(uevent) = fs::read_to_string(device_dir.join("uevent")) else {
            continue;
        };
        let Some((vendor, product)) = parse_hid_id(&uevent) else {
            continue;
        };
        if vendor != VENDOR_ID {
            continue;
        }
        let Ok(descriptor) = fs::read(device_dir.join("report_descriptor")) else {
            continue;
        };
        if !descriptor_supports_configuration(&descriptor) {
            continue;
        }
        let Ok(entries) = fs::read_dir(device_dir.join("hidraw")) else {
            continue;
        };
        let mut nodes = entries
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with("hidraw"))
            .collect::<Vec<_>>();
        nodes.sort();
        if let Some(node) = nodes.into_iter().next() {
            return Ok(
                (
                    Path::new("/dev").join(node),
                    product,
                ),
            );
        }
    }
    bail!("no Bloody A70 configuration interface found (is the mouse connected?)")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_usb_hid_id() {
        let uevent =
            "DRIVER=hid-generic\nHID_ID=0003:000009DA:000035DD\nHID_NAME=COMPANY  USB Device \n";
        assert_eq!(
            parse_hid_id(uevent),
            Some(
                (
                    0x09da, 0x35dd
                )
            )
        );
        assert_eq!(
            parse_hid_id("HID_ID=0005:000009DA:000035DD"),
            None
        );
        assert_eq!(
            parse_hid_id("HID_ID=0003:000009DA"),
            None
        );
        assert_eq!(
            parse_hid_id("HID_NAME=no id"),
            None
        );
    }

    #[test]
    fn matches_vendor_configuration_descriptor() {
        let descriptor = [
            0x06, 0x32, 0xff, 0x0a, 0xec, 0x04, 0x85, 0x07, 0x19, 0x01, 0x29, 0x3f, 0xb1, 0x02,
            0xc0,
        ];
        assert!(descriptor_supports_configuration(&descriptor));

        let no_feature = [
            0x06, 0x32, 0xff, 0x0a, 0xec, 0x04, 0x85, 0x07, 0x19, 0x01, 0x29, 0x3f, 0x81, 0x02,
            0xc0,
        ];
        assert!(!descriptor_supports_configuration(&no_feature));

        let other_usage = [0x06, 0x32, 0xff, 0x0a, 0x10, 0x00, 0x85, 0x07, 0xb1, 0x02];
        assert!(!descriptor_supports_configuration(&other_usage));
    }

    #[test]
    fn finds_connected_device() {
        let real_device = Path::new("/sys/bus/hid/devices/0003:09DA:35DD.0005/report_descriptor");
        if real_device.exists() {
            let (path, product) = find_config_hidraw().unwrap();
            assert_eq!(
                product,
                0x35dd
            );
            assert_eq!(
                path.parent(),
                Some(Path::new("/dev"))
            );
            assert!(path.file_name().unwrap().to_string_lossy().starts_with("hidraw"));
        }
    }
}
