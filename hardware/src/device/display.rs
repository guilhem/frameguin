//! The panel the board drives, as its EDID describes it: a part and no
//! control, read for the bill of materials alone.

use crate::drm;
use crate::edid::{self, Edid, Year};
use crate::part::{self, Detail, Firmware, Identity};
use crate::udev;

/// Every panel the board drives, in connector order. The touch
/// controller's version joins the one panel's firmware and is dropped
/// where a machine has more, nothing saying which panel it sits in
/// front of.
pub(crate) fn detect(controller: Option<Firmware>) -> Vec<Identity> {
    let mut panels: Vec<Identity> = drm::panels()
        .iter()
        .filter_map(|block| edid::parse(block))
        .map(|edid| {
            let vendor = udev::acpi_vendor(&edid.manufacturer).unwrap_or_default();
            of_edid(&edid, &vendor)
        })
        .collect();
    if let ([panel], Some(controller)) = (panels.as_mut_slice(), controller) {
        panel.firmware.push(controller);
    }
    panels
}

fn of_edid(edid: &Edid, vendor_name: &str) -> Identity {
    Identity {
        details: details(edid),
        ..part::edid(
            &edid.manufacturer,
            vendor_name,
            edid.product,
            &edid.name,
            &edid.serial,
        )
    }
}

fn details(edid: &Edid) -> Vec<Detail> {
    [
        edid.resolution
            .map(|(across, down)| Detail::Resolution { across, down }),
        edid.size
            .map(|(across, down)| Detail::PanelSize { across, down }),
        edid.depth.map(Detail::ColorDepth),
        edid.refresh
            .map(|(slowest, fastest)| Detail::RefreshRate { slowest, fastest }),
        edid.year.map(|year| match year {
            Year::Manufacture(year) => Detail::ManufactureYear(year),
            Year::Model(year) => Detail::ModelYear(year),
        }),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::{details, of_edid};
    use crate::edid::{Edid, Year, tests::panel};
    use crate::part::Detail;
    use crate::testing::display_identity;

    #[test]
    fn a_panel_is_named_by_what_its_edid_announced() {
        let resolved = "China Star Optoelectronics Technology Co., Ltd";
        assert_eq!(of_edid(&panel(), resolved), display_identity());
    }

    #[test]
    fn a_panel_is_identified_by_its_pnp_id_and_product_code() {
        assert_eq!(of_edid(&panel(), "").id, "edid:CSW:1322");
    }

    #[test]
    fn a_panel_stating_none_of_it_carries_no_rows() {
        let silent = Edid {
            size: None,
            depth: None,
            resolution: None,
            refresh: None,
            year: None,
            ..panel()
        };
        assert!(details(&silent).is_empty());
    }

    #[test]
    fn a_panel_dated_by_its_model_year_says_which_year_that_is() {
        let dated = Edid {
            year: Some(Year::Model(2025)),
            ..panel()
        };
        assert!(details(&dated).contains(&Detail::ModelYear(2025)));
    }
}
