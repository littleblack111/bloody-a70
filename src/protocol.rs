use anyhow::{Result, bail};

pub type Report = [u8; REPORT_SIZE];

pub const REPORT_ID: u8 = 0x07;
pub const REPORT_SIZE: usize = 64;

pub const OP_READ_CONFIG: u8 = 0x02;
pub const OP_SET_COLOR_SOURCE: u8 = 0x04;
pub const OP_SAVE: u8 = 0x0a;
pub const OP_BRIGHTNESS: u8 = 0x11;
pub const OP_RELOAD_LIGHTING: u8 = 0x17;
pub const OP_LIVE_LIGHTING: u8 = 0x18;
pub const OP_DEVICE_INFO: u8 = 0x1f;

pub const BRIGHTNESS_WRITE_FLAG_OFFSET: usize = 4;
pub const BRIGHTNESS_WRITE_FLAG: u8 = 0x80;
pub const BRIGHTNESS_LEVEL_OFFSET: usize = 8;
pub const MAX_BRIGHTNESS: u8 = 3;

pub const COLOR_SOURCE_OFFSET: usize = 9;
pub const HOST_COLOR_SOURCE: u8 = 0x02;
pub const SAVED_COLOR_SOURCE: u8 = 0x01;

pub const LIVE_EFFECT_OFFSET: usize = 8;
pub const LIVE_RED_OFFSET: usize = 9;
pub const LIVE_GREEN_OFFSET: usize = 10;
pub const LIVE_BLUE_OFFSET: usize = 11;
pub const EFFECT_CONSTANT: u8 = 0x02;

pub const CONFIG_USAGE_OFFSET: usize = 10;
pub const FIRMWARE_VERSION_OFFSET: usize = 12;
pub const FIRMWARE_FAMILY_OFFSET: usize = 20;

pub const CONFIG_USAGES: [u16; 3] = [0x04ec, 0x04ed, 0x04ef];
pub const FIRMWARE_FAMILY: u16 = 0x04ec;
pub const COLOR_FIRMWARE_VERSION: u8 = 0x13;
pub const COLOR_CONFIG_USAGES: [u16; 2] = [0x04ec, 0x04ef];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    pub configuration_usage: u16,
    pub firmware_family: u16,
    pub firmware_version: u8,
}

impl Identity {
    pub fn supports_live_color(&self) -> bool {
        self.firmware_version == COLOR_FIRMWARE_VERSION
            && COLOR_CONFIG_USAGES.contains(&self.configuration_usage)
    }
}

pub fn base_report(opcode: u8) -> Report {
    let mut report = [0; REPORT_SIZE];
    report[0] = REPORT_ID;
    report[1] = opcode;
    report
}

pub fn device_info_request() -> Report {
    base_report(OP_DEVICE_INFO)
}

pub fn read_config_request() -> Report {
    base_report(OP_READ_CONFIG)
}

pub fn brightness_read_request() -> Report {
    base_report(OP_BRIGHTNESS)
}

pub fn brightness_write_request(level: u8) -> Report {
    debug_assert!(level <= MAX_BRIGHTNESS);
    let mut report = base_report(OP_BRIGHTNESS);
    report[BRIGHTNESS_WRITE_FLAG_OFFSET] = BRIGHTNESS_WRITE_FLAG;
    report[BRIGHTNESS_LEVEL_OFFSET] = level;
    report
}

pub fn save_request() -> Report {
    base_report(OP_SAVE)
}

pub fn host_color_source_request() -> Report {
    let mut report = base_report(OP_SET_COLOR_SOURCE);
    report[COLOR_SOURCE_OFFSET] = HOST_COLOR_SOURCE;
    report
}

pub fn saved_color_source_request() -> Report {
    let mut report = base_report(OP_SET_COLOR_SOURCE);
    report[COLOR_SOURCE_OFFSET] = SAVED_COLOR_SOURCE;
    report
}

pub fn live_color_request(color: Color) -> Report {
    let mut report = base_report(OP_LIVE_LIGHTING);
    report[LIVE_EFFECT_OFFSET] = EFFECT_CONSTANT;
    report[LIVE_RED_OFFSET] = color.red;
    report[LIVE_GREEN_OFFSET] = color.green;
    report[LIVE_BLUE_OFFSET] = color.blue;
    report
}

pub fn reload_lighting_request() -> Report {
    base_report(OP_RELOAD_LIGHTING)
}

pub fn validate_brightness(level: u8) -> Result<u8> {
    if level > MAX_BRIGHTNESS {
        bail!("brightness must be 0..{MAX_BRIGHTNESS}");
    }
    Ok(level)
}

pub fn parse_identity(info: &Report, config: &Report) -> Result<Identity> {
    let usage = u16::from_le_bytes([info[CONFIG_USAGE_OFFSET], info[CONFIG_USAGE_OFFSET + 1]]);
    let family =
        u16::from_le_bytes([config[FIRMWARE_FAMILY_OFFSET], config[FIRMWARE_FAMILY_OFFSET + 1]]);
    let version = info[FIRMWARE_VERSION_OFFSET];
    if !CONFIG_USAGES.contains(&usage) {
        bail!("unsupported configuration usage 0x{usage:04x}");
    }
    if family != FIRMWARE_FAMILY {
        bail!("unexpected firmware family 0x{family:04x}");
    }
    Ok(
        Identity {
            configuration_usage: usage,
            firmware_family: family,
            firmware_version: version,
        },
    )
}

pub fn parse_color(text: &str) -> Result<Color> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        bail!("invalid color '{text}': expected RRGGBB (for example ff8000)");
    }
    let channel = |range: std::ops::Range<usize>| -> Result<u8> {
        Ok(
            u8::from_str_radix(
                &digits[range],
                16,
            )?,
        )
    };
    Ok(
        Color {
            red: channel(0..2)?,
            green: channel(2..4)?,
            blue: channel(4..6)?,
        },
    )
}

pub fn format_color(color: Color) -> String {
    format!(
        "{:02x}{:02x}{:02x}",
        color.red, color.green, color.blue
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_brightness_reports() {
        let off = brightness_write_request(0);
        let mut expected = [0; REPORT_SIZE];
        expected[..10].copy_from_slice(&[0x07, 0x11, 0, 0, 0x80, 0, 0, 0, 0, 0]);
        assert_eq!(
            off,
            expected
        );

        let full = brightness_write_request(3);
        assert_eq!(
            full[..10],
            [0x07, 0x11, 0, 0, 0x80, 0, 0, 0, 3, 0]
        );
        assert_eq!(
            full[10..],
            [0; REPORT_SIZE - 10]
        );

        assert_eq!(
            brightness_read_request().as_slice()[..2],
            [0x07, 0x11]
        );
        assert_eq!(
            save_request().as_slice()[..2],
            [0x07, 0x0a]
        );
    }

    #[test]
    fn builds_color_reports() {
        assert_eq!(
            host_color_source_request().as_slice()[..10],
            [0x07, 0x04, 0, 0, 0, 0, 0, 0, 0, 0x02]
        );
        assert_eq!(
            saved_color_source_request().as_slice()[..10],
            [0x07, 0x04, 0, 0, 0, 0, 0, 0, 0, 0x01]
        );
        let live = live_color_request(
            Color {
                red: 0xff,
                green: 0x80,
                blue: 0x00,
            },
        );
        assert_eq!(
            live.as_slice()[..12],
            [0x07, 0x18, 0, 0, 0, 0, 0, 0, 0x02, 0xff, 0x80, 0x00]
        );
        assert_eq!(
            live[12..],
            [0; REPORT_SIZE - 12]
        );
        assert_eq!(
            reload_lighting_request().as_slice()[..2],
            [0x07, 0x17]
        );
    }

    #[test]
    fn parses_identity_and_checks_family() {
        let mut info = device_info_request();
        info[CONFIG_USAGE_OFFSET..CONFIG_USAGE_OFFSET + 2]
            .copy_from_slice(&0x04ecu16.to_le_bytes());
        info[FIRMWARE_VERSION_OFFSET] = 0x13;
        let mut config = read_config_request();
        config[FIRMWARE_FAMILY_OFFSET..FIRMWARE_FAMILY_OFFSET + 2]
            .copy_from_slice(&0x04ecu16.to_le_bytes());

        let identity = parse_identity(
            &info, &config,
        )
        .unwrap();
        assert_eq!(
            identity.configuration_usage,
            0x04ec
        );
        assert_eq!(
            identity.firmware_family,
            0x04ec
        );
        assert_eq!(
            identity.firmware_version,
            0x13
        );
        assert!(identity.supports_live_color());

        let mut other_version = identity;
        other_version.firmware_version = 0x0f;
        assert!(!other_version.supports_live_color());
        let mut other_usage = identity;
        other_usage.configuration_usage = 0x04ed;
        assert!(!other_usage.supports_live_color());
        other_usage.configuration_usage = 0x04ef;
        assert!(other_usage.supports_live_color());

        info[CONFIG_USAGE_OFFSET..CONFIG_USAGE_OFFSET + 2]
            .copy_from_slice(&0x1234u16.to_le_bytes());
        assert!(
            parse_identity(
                &info, &config
            )
            .unwrap_err()
            .to_string()
            .contains("unsupported configuration usage 0x1234")
        );
        info[CONFIG_USAGE_OFFSET..CONFIG_USAGE_OFFSET + 2]
            .copy_from_slice(&0x04ecu16.to_le_bytes());
        config[FIRMWARE_FAMILY_OFFSET..FIRMWARE_FAMILY_OFFSET + 2]
            .copy_from_slice(&0x0000u16.to_le_bytes());
        assert!(
            parse_identity(
                &info, &config
            )
            .unwrap_err()
            .to_string()
            .contains("unexpected firmware family 0x0000")
        );
    }

    #[test]
    fn parses_colors() {
        assert_eq!(
            parse_color("ff8000").unwrap(),
            Color {
                red: 0xff,
                green: 0x80,
                blue: 0x00
            }
        );
        assert_eq!(
            parse_color("#00FF10").unwrap(),
            Color {
                red: 0x00,
                green: 0xff,
                blue: 0x10
            }
        );
        assert_eq!(
            format_color(parse_color("00ff10").unwrap()),
            "00ff10"
        );
        for invalid in ["", "ff80", "ff8000ff", "gg0000", "##ff0000"] {
            assert!(
                parse_color(invalid).is_err(),
                "{invalid}"
            );
        }
    }

    #[test]
    fn validates_brightness() {
        assert_eq!(
            validate_brightness(0).unwrap(),
            0
        );
        assert_eq!(
            validate_brightness(3).unwrap(),
            3
        );
        assert!(validate_brightness(4).is_err());
    }
}
