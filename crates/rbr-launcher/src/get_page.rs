//! The Get more modals opened from Cars, Stages and Co-drivers (gvrc.de's car list, the skin site, the stage sites,
//! Luppis's lists),
//! and the Import page (the sidebar's): drop zone and the last import (`content::ui`).

use egui::{Align, Layout, RichText};
use rbr_lang::t;

use crate::kit;
use crate::pages::Page;
use crate::theme::*;
use crate::Form;

/// The retail DVD's image on the Internet Archive (a link only: never downloaded for the player, nothing bundled).
const DISC_URL: &str = "https://archive.org/details/richard-burns-rally-149731fe";
/// RallySimFans' download of the full set of stages.
const RSF_URL: &str = "https://www.rallysimfans.hu/rbr/download.php?download=rsfrbr";
const BTB_URL: &str = "http://btbfin.blogspot.com/";
/// Assetto Corsa Rally Central's list of rally tracks, each with its author's download.
const AC_RALLY_URL: &str = "https://acrallycentral.com/tracks_all_rally/";
/// assettocorsa.club's track mods.
const AC_CLUB_URL: &str = "https://assettocorsa.club/mods/tracks/";
/// RBR Czech's stage downloads, in English.
const RBR_CZ_URL: &str = "https://rbr.onlineracing.cz/index.php?act=download&cat=19&setlng=eng";
/// Cortomaltese's stages on Ko-fi.
const KOFI_CORTO_URL: &str = "https://ko-fi.com/cortomaltess";
const VOICES_URL: &str = "https://luppisrbr.blogspot.com/p/compatible-co-driver-mods-v3.html";
const SKINS_URL: &str = "http://rbrskinscenter.free.fr/skins.php";
const NOTES_URL: &str = "https://luppisrbr.blogspot.com/p/how-to-install-pacenotes.html";

/// A site of a Get more modal: its title, where it is, what it is and what to do after downloading, and its URL.
struct Site {
    title: &'static str,
    host: &'static str,
    what: &'static str,
    url: &'static str,
}

fn stage_sites() -> [Site; 7] {
    [
        Site { title: t!("get.site.disc_title"), host: "archive.org", what: t!("get.site.disc"), url: DISC_URL },
        Site { title: "RallySimFans", host: "rallysimfans.hu", what: t!("get.site.rsf"), url: RSF_URL },
        Site { title: "BTBfin", host: "btbfin.blogspot.com", what: t!("get.site.btbfin"), url: BTB_URL },
        Site { title: "RBR Czech", host: "rbr.onlineracing.cz", what: t!("get.site.rbr_czech"), url: RBR_CZ_URL },
        Site {
            title: "AC Rally Central",
            host: "acrallycentral.com",
            what: t!("get.site.ac_rally"),
            url: AC_RALLY_URL,
        },
        Site { title: "Assetto Corsa Club", host: "assettocorsa.club", what: t!("get.site.ac_club"), url: AC_CLUB_URL },
        Site { title: "Cortomaltese", host: "ko-fi.com", what: t!("get.site.cortomaltese"), url: KOFI_CORTO_URL },
    ]
}

fn codriver_sites() -> [Site; 2] {
    [
        Site {
            title: t!("get.site.codrivers_title"),
            host: "luppisrbr.blogspot.com",
            what: t!("get.site.codrivers"),
            url: VOICES_URL,
        },
        Site {
            title: t!("get.site.notes_title"),
            host: "luppisrbr.blogspot.com",
            what: t!("get.site.notes"),
            url: NOTES_URL,
        },
    ]
}

fn skin_sites() -> [Site; 1] {
    [Site { title: "RBR Skins Center", host: "rbrskinscenter.free.fr", what: t!("get.site.skins"), url: SKINS_URL }]
}

/// What the Get more modal offers: gvrc.de's cars, the skin site, the stage sites or the co-driver links.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GetMore {
    Cars,
    Skins,
    Stages,
    Codrivers,
}

impl GetMore {
    fn title(self) -> &'static str {
        match self {
            GetMore::Cars => t!("get.more_cars"),
            GetMore::Skins => t!("get.more_skins"),
            GetMore::Stages => t!("get.more_stages"),
            GetMore::Codrivers => t!("get.more_codrivers"),
        }
    }
}

/// The sites' rows: a title with its host, what it is, and Open site.
fn sites_ui(ui: &mut egui::Ui, sites: &[Site]) {
    kit::panel(ui, |rows| {
        for site in sites {
            rows.full(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(t!("get.open_site")).clicked() {
                        crate::crash::open(site.url.as_ref());
                    }
                    ui.with_layout(Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(site.title).family(medium()).color(TEXT));
                            ui.label(RichText::new(site.host).font(mono(11.5)).color(TEXT_3));
                        });
                        ui.add(egui::Label::new(RichText::new(site.what).size(12.0).color(TEXT_2)).wrap());
                        ui.add_space(10.0);
                    });
                });
            });
        }
    });
}

/// The heading of what is not ours, under our own packs, and what to do with it.
fn community(ui: &mut egui::Ui, about: &str) {
    ui.add_space(8.0);
    kit::group_label(ui, t!("get.community"), None);
    kit::hint(ui, about);
    ui.add_space(8.0);
}

impl Form {
    /// Opens the Get more modal over its page (Cars, Stages or Co-drivers).
    pub fn open_get_more(&mut self, what: GetMore) {
        // Over the first start's last step, it stays.
        self.page = match what {
            _ if self.page.first_start() => self.page,
            GetMore::Cars | GetMore::Skins => Page::Cars,
            GetMore::Stages => Page::Stages,
            GetMore::Codrivers => Page::Codrivers,
        };
        self.get_more = Some(what);
        if what == GetMore::Cars {
            self.open_car_list();
        }
    }

    /// The Get more modal, when open.
    pub fn get_more_modal(&mut self, ctx: &egui::Context) {
        let Some(what) = self.get_more else { return };
        let (mut close, mut import, mut dirt) = (false, false, false);
        let result = match what {
            GetMore::Cars => {
                self.open_car_list();
                let about = self.cars_subtitle();
                let foot = self.cars_footer();
                let mut action = None;
                let result = kit::modal(
                    ctx,
                    "get more",
                    what.title(),
                    None,
                    |ui| {
                        kit::group_label(ui, t!("get.from_rerbr"), None);
                        self.gallery_ui(ui, crate::official::Kind::Car);
                        community(ui, &about);
                        self.cars_body(ui);
                        ui.add_space(8.0);
                        kit::hint(ui, t!("get.cars_what"));
                        import = kit::link(ui, t!("get.import_them")).clicked();
                    },
                    |ui| action = crate::gvrc::cars_footer_ui(&foot, ui),
                );
                if let Some(action) = action {
                    self.apply_cars_action(action);
                }
                result
            }
            GetMore::Skins | GetMore::Stages | GetMore::Codrivers => {
                let (subtitle, sites): (_, &[Site]) = match what {
                    GetMore::Skins => (Some(t!("get.skins_what")), &skin_sites()),
                    GetMore::Stages => (None, &stage_sites()),
                    _ => (Some(t!("get.codrivers_what")), &codriver_sites()),
                };
                kit::modal(
                    ctx,
                    "get more",
                    what.title(),
                    subtitle,
                    |ui| {
                        if what == GetMore::Codrivers {
                            self.codriver_catalog_ui(ui);
                            ui.add_space(12.0);
                        }
                        if what == GetMore::Stages {
                            kit::group_label(ui, t!("get.from_rerbr"), None);
                            self.gallery_ui(ui, crate::official::Kind::Stage);
                            community(ui, t!("get.stages_what"));
                            dirt = self.dirt_card_ui(ui);
                            ui.add_space(12.0);
                        }
                        sites_ui(ui, sites)
                    },
                    |ui| {
                        close = ui.button(t!("get.done")).clicked();
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            ui.label(RichText::new(t!("get.downloaded")).color(TEXT_2));
                            import = kit::link(ui, t!("get.import_files")).clicked();
                        });
                    },
                )
            }
        };
        if import {
            self.page = Page::Import;
        }
        // Get more stays open when the folder dialog is cancelled.
        let dirt = dirt && self.open_dirt();
        if close || import || dirt || result.closed() {
            self.get_more = None;
            self.gallery_closed(what);
            self.codriver_focus.clear();
            if what == GetMore::Cars {
                self.close_car_list();
            }
        }
    }

    /// The Import page: the drop zone and the last import.
    pub fn import_page(&mut self, ui: &mut egui::Ui) {
        kit::page_header(ui, t!("common.import"), Some(t!("get.import_what")), |_| {});
        kit::body(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("import").auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(680.0);
                self.drop_zone_ui(ui);
                ui.add_space(20.0);
                // The result of a drop is under the drop zone; the lists are reference.
                if !self.content.notice.is_empty() {
                    self.last_import_ui(ui);
                    ui.add_space(20.0);
                }
                self.supported_ui(ui);
                ui.add_space(20.0);
                kit::group_label(ui, t!("get.owned_game"), None);
                if self.dirt_card_ui(ui) {
                    self.open_dirt();
                }
                ui.add_space(10.0);
            });
        });
    }
}
