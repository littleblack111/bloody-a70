mod device;
mod protocol;

use std::process::ExitCode;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};

use device::Device;
use protocol::{
    BRIGHTNESS_LEVEL_OFFSET, Color, Identity, MAX_BRIGHTNESS, brightness_read_request,
    brightness_write_request, device_info_request, format_color, host_color_source_request,
    live_color_request, parse_color, parse_identity, read_config_request, reload_lighting_request,
    save_request, saved_color_source_request, validate_brightness,
};

#[derive(Parser)]
#[command(
    name = "bloody-a70",
    version,
    about = "Control the lighting of an A4Tech Bloody A70 mouse on Linux"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Show device identity and active brightness
    Status,
    /// Turn body and wheel lighting off (brightness 0, saved to the mouse)
    Off,
    /// Turn lighting on at full brightness (level 3, saved to the mouse)
    On,
    /// Set active brightness and save it to the mouse
    #[command(visible_alias = "level")]
    Brightness {
        /// Brightness level from 0 to 3
        level: u8,
    },
    /// Show a constant color immediately (live only; resets on reconnect)
    Color {
        /// Color as RRGGBB, for example ff8000
        color: String,
    },
    /// Restore the saved lighting effect after `color`
    ColorReset,
}

fn identify(device: &Device) -> Result<Identity> {
    let info = device.exchange(&device_info_request())?;
    let config = device.exchange(&read_config_request())?;
    parse_identity(
        &info, &config,
    )
}

fn read_brightness(device: &Device) -> Result<u8> {
    let reply = device.exchange(&brightness_read_request())?;
    let level = reply[BRIGHTNESS_LEVEL_OFFSET];
    if level > MAX_BRIGHTNESS {
        bail!("unexpected brightness value 0x{level:02x}");
    }
    Ok(level)
}

fn write_brightness(device: &Device, level: u8) -> Result<()> {
    device.send(&brightness_write_request(level))?;
    let active = read_brightness(device)?;
    if active != level {
        bail!("mouse reports brightness {active}, expected {level}");
    }
    Ok(())
}

fn show_identity(device: &Device, identity: &Identity) {
    println!(
        "Device: {} (09da:{:04x}, configuration ff32:{:04x}, firmware family {:04x}, firmware 0x{:02x})",
        device.path().display(),
        device.product_id(),
        identity.configuration_usage,
        identity.firmware_family,
        identity.firmware_version
    );
}

fn cmd_status(device: &Device) -> Result<()> {
    let identity = identify(device)?;
    show_identity(
        device, &identity,
    );
    let level = read_brightness(device)?;
    println!("Brightness: {level}/{MAX_BRIGHTNESS}");
    Ok(())
}

fn cmd_set(device: &Device, level: u8) -> Result<()> {
    validate_brightness(level)?;
    identify(device)?;
    let before = read_brightness(device)?;
    write_brightness(
        device, level,
    )?;
    device.send(&save_request())?;
    println!("Brightness: {before}/{MAX_BRIGHTNESS} -> {level}/{MAX_BRIGHTNESS} (saved)");
    if level == 0 {
        println!("Body and wheel lighting should now be off.");
    }
    Ok(())
}

fn require_color_support(identity: &Identity) -> Result<()> {
    if !identity.supports_live_color() {
        bail!(
            "color control needs A70 firmware 0x13 on configuration 0x04ec or 0x04ef (found firmware 0x{:02x}, configuration 0x{:04x})",
            identity.firmware_version,
            identity.configuration_usage
        );
    }
    Ok(())
}

fn cmd_color(device: &Device, color: Color) -> Result<()> {
    let identity = identify(device)?;
    require_color_support(&identity)?;
    device.send(&host_color_source_request())?;
    device.send(&live_color_request(color))?;
    println!(
        "Lighting color: {} (live; until the mouse reconnects or `color-reset`)",
        format_color(color)
    );
    if read_brightness(device)? == 0 {
        println!("Note: brightness is 0, so the LEDs stay dark; run `on` or `brightness N` first.");
    }
    Ok(())
}

fn cmd_color_reset(device: &Device) -> Result<()> {
    let identity = identify(device)?;
    require_color_support(&identity)?;
    device.send(&saved_color_source_request())?;
    device.send(&reload_lighting_request())?;
    println!("Restored the saved lighting effect.");
    Ok(())
}

fn run(cli: Cli) -> Result<()> {
    match cli.command {
        Command::Status => cmd_status(&Device::open()?),
        Command::Off => cmd_set(
            &Device::open()?,
            0,
        ),
        Command::On => cmd_set(
            &Device::open()?,
            MAX_BRIGHTNESS,
        ),
        Command::Brightness {
            level,
        } => {
            validate_brightness(level)?;
            cmd_set(
                &Device::open()?,
                level,
            )
        }
        Command::Color {
            color,
        } => {
            let color = parse_color(&color)?;
            cmd_color(
                &Device::open()?,
                color,
            )
        }
        Command::ColorReset => cmd_color_reset(&Device::open()?),
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("bloody-a70: {error:#}");
            ExitCode::FAILURE
        }
    }
}
