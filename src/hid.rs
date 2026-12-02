use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

unsafe extern "C" {
    fn srazer_kraken_check(fd: libc::c_int) -> libc::c_int;
    fn srazer_kraken_poll(fd: libc::c_int) -> libc::c_int;
    fn srazer_kraken_led(fd: libc::c_int, on: libc::c_int) -> libc::c_int;
}

/// Opens the currently connected Kraken HID interface without claiming it from the kernel.
pub fn open() -> io::Result<Device> {
    let mut found = None;
    for entry in fs::read_dir("/sys/class/hidraw")?.flatten() {
        let identity = fs::read_to_string(entry.path().join("device/uevent")).unwrap_or_default();
        if identity
            .lines()
            .any(|line| line == "HID_ID=0003:00001532:00000527")
        {
            if found.is_some() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Mais de um Kraken Ultimate conectado",
                ));
            }
            found = Some(Path::new("/dev").join(entry.file_name()));
        }
    }
    let path =
        found.ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "HID do Kraken ausente"))?;
    let open = |write| {
        OpenOptions::new().read(true).write(write)
            .custom_flags(libc::O_NONBLOCK).open(&path)
    };
    let (file, writable) = match open(true) {
        Ok(file) => (file, true),
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            (open(false)?, false)
        }
        Err(error) => return Err(error),
    };
    let verified = unsafe { srazer_kraken_check(file.as_raw_fd()) };
    if verified < 0 {
        return Err(io::Error::from_raw_os_error(-verified));
    }
    Ok(Device { file, writable })
}

pub struct Device {
    file: File,
    pub writable: bool,
}

impl Device {
    /// Reads THX presses without consuming reports from another device.
    pub fn pending(&self) -> io::Result<u8> {
        pending(&self.file)
    }

    /// Sends a single white LED output report via the USB control endpoint.
    pub fn set_led(&self, on: bool) -> io::Result<()> {
        if !self.writable {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let result = unsafe { srazer_kraken_led(self.file.as_raw_fd(), on.into()) };
        if result < 0 {
            return Err(io::Error::from_raw_os_error(-result));
        }
        Ok(())
    }
}

fn pending(file: &File) -> io::Result<u8> {
    let result = unsafe { srazer_kraken_poll(file.as_raw_fd()) };
    if result < 0 {
        return Err(io::Error::from_raw_os_error(-result));
    }
    Ok(result as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::fd::OwnedFd;
    use std::os::unix::net::UnixDatagram;

    #[test]
    fn reads_each_press_once_and_ignores_all_other_packets() {
        let (transmitter, receiver) = UnixDatagram::pair().unwrap();
        receiver.set_nonblocking(true).unwrap();
        let input = File::from(OwnedFd::from(receiver));
        for packet in [
            &[0x02, 0x10, 0x00][..], &[0x01, 0x01], &[0x0a, 0x01],
            &[0x02, 0x10], &[0x02, 0x10, 0x00, 0x01], &[0x02, 0x10, 0x00],
        ] {
            transmitter.send(packet).unwrap();
        }
        assert_eq!(pending(&input).unwrap(), 2);
        assert_eq!(pending(&input).unwrap(), 0);
    }
}
