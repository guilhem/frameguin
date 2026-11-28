//! A stub pack's figures and a stub port, for this crate's tests and those
//! of the crates above it.

use std::num::NonZeroU32;

use crate::control::battery::ChargeSpeeds;
use frameguin_contract::{
    Attached, BatteryState, Cable, CableKind, CableLatency, CableRating, CableSpeed, CcPolarity,
    ChargeCurrentLimit, ChargeFlow, DataRole, Epr, ExtenderStage, ExtenderState, PassiveLatency,
    PdContract, PortMask, PortPartner, PortReading, PortRegisters, PortState, PowerRole,
    SupplyKind, UsbSpeed,
};

/// A 4640 mAh pack, the Laptop 13's.
pub const CAPACITY: u32 = 4640;

/// That pack's charge speeds.
pub const SPEEDS: ChargeSpeeds = ChargeSpeeds::new(CAPACITY);

/// # Panics
///
/// On zero, which is no limit rather than a cap.
#[must_use]
pub const fn cap(milliamps: u32) -> ChargeCurrentLimit {
    ChargeCurrentLimit::Limit(NonZeroU32::new(milliamps).unwrap())
}

/// Mid-charge on the same pack's four cells.
pub const MILLIVOLTS: u32 = 15_400;

/// What that pack is rated at, which is what its energy is measured against
/// however charged it happens to be.
pub const NOMINAL_MILLIVOLTS: u32 = 15_640;

#[must_use]
pub fn state(flow: ChargeFlow, milliamps: u32) -> BatteryState {
    BatteryState {
        percent: 62,
        flow,
        milliamps,
        millivolts: MILLIVOLTS,
    }
}

#[must_use]
pub fn port(index: u8) -> PortState {
    PortState {
        index,
        ..on(reading(index))
    }
}

#[must_use]
pub fn on(reading: PortReading) -> PortState {
    PortState {
        index: 0,
        mask: PortMask::On(reading, None),
    }
}

/// A cable of `kind` that carries USB 2.0.
#[must_use]
pub const fn cable(kind: CableKind) -> Cable {
    Cable {
        speed: Some(CableSpeed::Usb2),
        kind,
    }
}

/// A passive cable of about 1 m.
#[must_use]
pub const fn passive(rating: CableRating) -> CableKind {
    CableKind::Passive {
        latency: Some(PassiveLatency::Within(CableLatency::Under10Ns)),
        rating,
    }
}

/// An offer of `kind` declaring nothing past its kind.
#[must_use]
pub fn offer(kind: SupplyKind) -> PdContract {
    PdContract {
        kind,
        peak: None,
        power_limited: None,
        capability_mismatch: false,
    }
}

/// `reading` with its controller's registers read: `millivolts` measured on
/// the bus, under an offer of `kind` or none.
#[must_use]
pub fn measured(reading: &PortReading, kind: Option<SupplyKind>, millivolts: u16) -> PortReading {
    PortReading {
        registers: Some(PortRegisters {
            cable: None,
            pd: kind.map(offer),
            measured_millivolts: millivolts,
        }),
        ..*reading
    }
}

/// The first port charging under a 100 W contract, every other empty.
#[must_use]
pub fn reading(index: u8) -> PortReading {
    let charging = index == 0;
    PortReading {
        partner: if charging {
            PortPartner::Source
        } else {
            PortPartner::Nothing
        },
        contract: charging,
        power_role: PowerRole::Sink,
        data_role: if charging {
            DataRole::DownstreamFacing
        } else {
            DataRole::UpstreamFacing
        },
        millivolts: if charging { 20_000 } else { 0 },
        milliamps: if charging { 5000 } else { 0 },
        charging,
        video: false,
        vconn: charging,
        cc: CcPolarity::Cc1,
        epr: Epr::Unsupported,
        registers: None,
    }
}

/// An extender in its second stage, holding the pack between 85 and 87%.
pub const SECOND_STAGE: ExtenderState = ExtenderState {
    enabled: true,
    stage: ExtenderStage::Second,
    trigger_days: 5,
    first_stage_seconds: None,
    reset_minutes: 30,
    reset_seconds: Some(30 * 60),
    held: Some((85, 87)),
};

/// The same extender in its first stage, holding between 90 and 95%.
pub const FIRST_STAGE: ExtenderState = ExtenderState {
    stage: ExtenderStage::First,
    held: Some((90, 95)),
    ..SECOND_STAGE
};

/// A Framework expansion card announcing `product`, on the chipset's
/// controller.
#[must_use]
pub fn card(product: &str) -> Attached {
    Attached {
        controller: "0000:00:14.0".to_owned(),
        root_port: 5,
        vendor_id: 0x32ac,
        product_id: 0x0002,
        manufacturer: "Framework".to_owned(),
        product: product.to_owned(),
        speed: UsbSpeed::Full,
        firmware: String::new(),
        network: Vec::new(),
        storage: Vec::new(),
    }
}
