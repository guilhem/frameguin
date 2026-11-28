//! The privacy switches: one row naming where both switches sit, and
//! a page with a row for each.
//!
//! What each value is *called* is `frameguin_modelview::privacy_switches`'s.

use std::rc::Rc;

use adw::prelude::*;
use frameguin_model::reading::Request;
use frameguin_modelview::privacy_switches::{switch_label, switches_summary};

use super::{Section, Sidebar};
use crate::reading::Feed;
use crate::report::value;

pub(super) fn add(sidebar: &Rc<Sidebar>, section: Section, feed: &Rc<Feed>) {
    let page = adw::PreferencesPage::new();
    let group = adw::PreferencesGroup::new();
    let camera = value(&group, "Camera");
    let microphone = value(&group, "Microphone");
    page.add(&group);
    let row = sidebar.add(section, "Privacy", &page);

    sidebar.follow(feed, Request::PRIVACY_SWITCHES, move |reading| {
        if let Some(switches) = reading.privacy_switches {
            row.set_subtitle(&switches_summary(switches));
            camera.set_label(switch_label(switches.camera));
            microphone.set_label(switch_label(switches.microphone));
        }
    });
}
