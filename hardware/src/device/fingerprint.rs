//! The fingerprint reader, read for the bill of materials alone. What the
//! EC's fingerprint commands drive is the power button's LED, which is
//! `power_led.rs`.

use crate::part::{self, Identity, PartKind};
use crate::usb::{self, BusDevice};

/// The sensor Framework fits, by its maker's ids. Goodix sells to whoever
/// buys, so this id names the module and not the machine it is fitted to.
const GOODIX_VID: u16 = 0x27c6;
const READER_PID: u16 = 0x609c;

pub(crate) fn detect(bus: &[BusDevice]) -> Option<Identity> {
    usb::matching(bus, GOODIX_VID, &[READER_PID])
        .map(|device| part::of_usb(PartKind::Fingerprint, device))
}

#[cfg(test)]
mod tests {
    use super::detect;
    use crate::part::{Firmware, FirmwareKind, PartKind};
    use crate::testing::{reader, webcam};
    use crate::usb::BusDevice;

    #[test]
    fn the_reader_is_a_part_under_its_maker_s_words() {
        let identity = detect(&[webcam(), reader()]).expect("the reader was found");
        assert_eq!(identity.kind, PartKind::Fingerprint);
        assert_eq!(identity.vendor, "27c6");
        assert_eq!(identity.vendor_name, "Goodix Technology Co., Ltd.");
        assert_eq!(identity.model, "Goodix Fingerprint USB Device");
        assert_eq!(identity.id, "usb:27c6:609c");
        assert_eq!(
            identity.firmware,
            vec![Firmware::new(FirmwareKind::Own, "1.0.0")]
        );
    }

    #[test]
    fn a_sensor_of_another_make_is_not_this_part() {
        let other = BusDevice {
            vendor_id: 0x06cb,
            ..reader()
        };
        assert!(detect(&[other]).is_none());
    }

    #[test]
    fn a_machine_with_no_reader_on_the_bus_has_none() {
        assert!(detect(&[webcam()]).is_none());
    }
}
