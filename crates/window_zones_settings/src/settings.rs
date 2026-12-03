//! The settings window: a header with Reload and Save, then the Bindings and Zones pages.

use std::path::PathBuf;

use gpui::prelude::FluentBuilder as _;
use gpui::{
    App, AppContext as _, ClickEvent, Context, Div, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Window, div, px,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::dialog::DialogFooter;
use gpui_component::kbd::Kbd;
use gpui_component::notification::Notification;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tab::{Tab, TabBar};
use gpui_component::tag::Tag;
use gpui_component::{
    ActiveTheme as _, Disableable as _, IconName, Sizable as _, TitleBar, WindowExt as _, h_flex,
    v_flex,
};
use window_zones::zones::ALL_BUILT_IN_ZONES;
use window_zones::{Action, AppConfig, rect_for_zone};

use crate::document::{ConfigDocument, Edit};
use crate::forms::{BindingForm, EditForm, ZoneForm};
use crate::present::{PREVIEW_AREA, describe_action, hotkey_keys, zone_preview};

pub(crate) struct SettingsWindow {
    path: PathBuf,
    /// The loaded config, or why it cannot be edited.
    document: Result<ConfigDocument, String>,
    page: usize,
    close_confirmation_open: bool,
}

impl SettingsWindow {
    pub(crate) fn new(path: PathBuf) -> Self {
        let document = ConfigDocument::load(path.clone()).map_err(|error| error.to_string());
        Self {
            path,
            document,
            page: 0,
            close_confirmation_open: false,
        }
    }

    fn reload(&mut self, cx: &mut Context<'_, Self>) {
        self.document = ConfigDocument::load(self.path.clone()).map_err(|error| error.to_string());
        cx.notify();
    }

    /// Writes the edits to the config file; returns whether they were written.
    fn save(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> bool {
        let Ok(document) = &mut self.document else {
            return false;
        };
        let saved = document.save();
        let notification = match &saved {
            Ok(()) => Notification::success(
                "Saved. A running Window Zones reloads it, or reports why it kept the old bindings.",
            ),
            Err(error) => Notification::error(error.to_string()),
        };
        window.push_notification(notification, cx);
        cx.notify();
        saved.is_ok()
    }

    /// Whether the window may close now. With unsaved changes it asks what to do with them instead.
    pub(crate) fn may_close(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> bool {
        let dirty = self.document.as_ref().is_ok_and(ConfigDocument::is_dirty);
        if dirty && !self.close_confirmation_open {
            self.close_confirmation_open = true;
            confirm_close(cx.entity(), window, cx);
        }
        !dirty
    }

    fn apply(&mut self, edit: Edit, cx: &mut Context<'_, Self>) -> Result<(), String> {
        let Ok(document) = &mut self.document else {
            return Err("The config is not loaded".to_string());
        };
        document.apply(edit).map_err(|error| error.to_string())?;
        cx.notify();
        Ok(())
    }

    fn apply_or_notify(&mut self, edit: Edit, window: &mut Window, cx: &mut Context<'_, Self>) {
        if let Err(error) = self.apply(edit, cx) {
            window.push_notification(Notification::error(error), cx);
        }
    }

    fn open_binding_form(
        &mut self,
        index: Option<usize>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Ok(document) = &self.document else {
            return;
        };
        let config = document.config();
        let zones = zone_names(config).map(SharedString::from).collect();
        let binding = index.map(|index| config.bindings[index].clone());
        let form = cx.new(|cx| BindingForm::new(index, binding.as_ref(), zones, window, cx));
        let title = if index.is_some() {
            "Edit binding"
        } else {
            "Add binding"
        };
        open_form(title, form, cx.entity(), window, cx);
    }

    fn open_zone_form(
        &mut self,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let Ok(document) = &self.document else {
            return;
        };
        let previous = name.and_then(|name| {
            let zone = *document.config().zones.get(&name)?;
            Some((name, zone))
        });
        let form = cx.new(|cx| {
            ZoneForm::new(
                previous.as_ref().map(|(name, zone)| (name.as_str(), *zone)),
                window,
                cx,
            )
        });
        let title = if previous.is_some() {
            "Edit zone"
        } else {
            "Add zone"
        };
        open_form(title, form, cx.entity(), window, cx);
    }

    fn header(&self, cx: &Context<'_, Self>) -> Div {
        let theme = cx.theme();
        let (summary, dirty) = match &self.document {
            Ok(document) => {
                let config = document.config();
                (
                    format!(
                        "{} bindings · {} custom zones",
                        config.bindings.len(),
                        config.zones.len()
                    ),
                    document.is_dirty(),
                )
            }
            Err(_) => ("Not loaded".to_string(), false),
        };
        h_flex()
            .gap_3()
            .px_6()
            .pt_4()
            .pb_3()
            .child(
                v_flex()
                    .flex_1()
                    .gap_1()
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child("Window Zones"),
                            )
                            .when(dirty, |title| {
                                title.child(Tag::warning().child("Unsaved changes"))
                            }),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(summary),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(self.path.display().to_string()),
                    ),
            )
            .child(
                Button::new("reload")
                    .outline()
                    .icon(IconName::RefreshCw)
                    .label(if dirty { "Discard changes" } else { "Reload" })
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.reload(cx))),
            )
            .child(
                Button::new("save")
                    .primary()
                    .icon(IconName::Check)
                    .label("Save")
                    .disabled(!dirty)
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.save(window, cx);
                    })),
            )
    }

    fn bindings_page(config: &AppConfig, cx: &Context<'_, Self>) -> Div {
        let theme = cx.theme();
        let rows = config.bindings.iter().enumerate().map(|(index, binding)| {
            h_flex()
                .gap_4()
                .px_4()
                .py_2p5()
                .rounded(theme.radius_lg)
                .border_1()
                .border_color(theme.border)
                .bg(theme.popover)
                .child(
                    h_flex()
                        .w(px(260.))
                        .flex_none()
                        .gap_1()
                        .children(hotkey_keys(&binding.hotkey).map(Kbd::label)),
                )
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .child(describe_action(&binding.action)),
                )
                .child(
                    Button::new(("edit-binding", index))
                        .ghost()
                        .small()
                        .label("Edit")
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.open_binding_form(Some(index), window, cx);
                        })),
                )
                .child(
                    Button::new(("remove-binding", index))
                        .ghost()
                        .small()
                        .icon(IconName::Delete)
                        .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                            this.apply_or_notify(Edit::RemoveBinding(index), window, cx);
                        })),
                )
        });
        let rows: Vec<_> = rows.collect();
        v_flex()
            .gap_2()
            .child(section(
                "Hotkeys",
                "Each hotkey runs one action on the focused window.",
                Button::new("add-binding")
                    .primary()
                    .small()
                    .icon(IconName::Plus)
                    .label("Add binding")
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.open_binding_form(None, window, cx);
                    })),
                cx,
            ))
            .when(rows.is_empty(), |page| {
                page.child(
                    div()
                        .py_6()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child("No bindings yet."),
                )
            })
            .children(rows)
    }

    fn zones_page(config: &AppConfig, cx: &Context<'_, Self>) -> Div {
        let built_in = ALL_BUILT_IN_ZONES
            .iter()
            .map(|zone| (zone.name().to_string(), false));
        let custom = config.zones.keys().map(|name| (name.clone(), true));
        let cards: Vec<_> = built_in
            .chain(custom)
            .enumerate()
            .map(|(index, (name, custom))| zone_card(index, &name, custom, config, cx))
            .collect();
        v_flex()
            .gap_2()
            .child(section(
                "Zones",
                "Built-in zones are always there; custom zones are percentages of the display's usable area.",
                Button::new("add-zone")
                    .primary()
                    .small()
                    .icon(IconName::Plus)
                    .label("Add zone")
                    .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                        this.open_zone_form(None, window, cx);
                    })),
                cx,
            ))
            .child(h_flex().flex_wrap().items_start().gap_3().children(cards))
    }

    fn load_problem(error: &str, cx: &Context<'_, Self>) -> Div {
        let theme = cx.theme();
        v_flex()
            .m_6()
            .gap_3()
            .p_4()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.danger)
            .child(
                div()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child("This config cannot be edited"),
            )
            .child(
                div()
                    .text_sm()
                    .font_family(theme.mono_font_family.clone())
                    .child(error.to_string()),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("Fix the file in a text editor, then reload it here."),
            )
    }
}

impl Render for SettingsWindow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let header = self.header(cx);
        let body = match &self.document {
            Err(error) => Self::load_problem(error, cx),
            Ok(document) => {
                let config = document.config();
                let page = if self.page == 0 {
                    Self::bindings_page(config, cx)
                } else {
                    Self::zones_page(config, cx)
                };
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .child(
                        TabBar::new("pages")
                            .px_6()
                            .child(Tab::new().label("Bindings"))
                            .child(Tab::new().label("Zones"))
                            .selected_index(self.page)
                            .on_click(cx.listener(|this, page: &usize, _, cx| {
                                this.page = *page;
                                cx.notify();
                            })),
                    )
                    .child(
                        div().flex_1().min_h_0().child(
                            v_flex()
                                .id("page")
                                .size_full()
                                .px_6()
                                .py_4()
                                .child(page)
                                .overflow_y_scrollbar(),
                        ),
                    )
            }
        };
        let theme = cx.theme();
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                TitleBar::new()
                    .on_close_window(cx.listener(|this, _: &ClickEvent, window, cx| {
                        if this.may_close(window, cx) {
                            window.remove_window();
                        }
                    }))
                    .child(div().text_sm().child("Window Zones Settings")),
            )
            .child(header)
            .child(body)
    }
}

fn confirm_close(settings: Entity<SettingsWindow>, window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, move |dialog, _, _| {
        let settings = settings.clone();
        let dismissed = settings.clone();
        let keep_editing = settings.clone();
        dialog
            .title("Discard unsaved changes?")
            .w(px(480.))
            .on_close(move |_, _, cx| {
                dismissed.update(cx, |settings, _| settings.close_confirmation_open = false);
            })
            .child("Your edits are not in the config file yet.")
            .footer(
                DialogFooter::new()
                    .child(Button::new("keep-editing").label("Keep editing").on_click(
                        move |_, window, cx| {
                            keep_editing.update(cx, |settings, _| {
                                settings.close_confirmation_open = false;
                            });
                            window.close_dialog(cx);
                        },
                    ))
                    .child(
                        Button::new("discard")
                            .danger()
                            .label("Discard and close")
                            .on_click(|_, window, _| window.remove_window()),
                    )
                    .child(
                        Button::new("save-and-close")
                            .primary()
                            .label("Save and close")
                            .on_click(move |_, window, cx| {
                                let saved = settings.update(cx, |settings, cx| {
                                    settings.close_confirmation_open = false;
                                    settings.save(window, cx)
                                });
                                if saved {
                                    window.remove_window();
                                } else {
                                    window.close_dialog(cx);
                                }
                            }),
                    ),
            )
    });
}

fn open_form<F: EditForm>(
    title: &'static str,
    form: Entity<F>,
    settings: Entity<SettingsWindow>,
    window: &mut Window,
    cx: &mut App,
) {
    window.open_dialog(cx, move |dialog, _, _| {
        let submit_form = form.clone();
        let settings = settings.clone();
        dialog.title(title).w(px(560.)).child(form.clone()).footer(
            DialogFooter::new()
                .child(
                    Button::new("cancel")
                        .label("Cancel")
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                )
                .child(Button::new("apply").primary().label("Apply").on_click(
                    move |_, window, cx| {
                        let applied = submit_form.read(cx).edit(cx).and_then(|edit| {
                            settings.update(cx, |settings, cx| settings.apply(edit, cx))
                        });
                        match applied {
                            Ok(()) => window.close_dialog(cx),
                            Err(error) => submit_form.update(cx, |form, cx| {
                                form.show_error(error.into());
                                cx.notify();
                            }),
                        }
                    },
                )),
        )
    });
}

/// Every zone a binding can move to: built-ins first, then custom zones.
fn zone_names(config: &AppConfig) -> impl Iterator<Item = String> + '_ {
    ALL_BUILT_IN_ZONES
        .iter()
        .map(|zone| zone.name().to_string())
        .chain(config.zones.keys().cloned())
}

fn section(title: &'static str, description: &'static str, action: Button, cx: &App) -> Div {
    h_flex()
        .gap_4()
        .pb_2()
        .child(
            v_flex()
                .flex_1()
                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(title))
                .child(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(description),
                ),
        )
        .child(action)
}

fn zone_card(
    index: usize,
    name: &str,
    custom: bool,
    config: &AppConfig,
    cx: &Context<'_, SettingsWindow>,
) -> Div {
    let theme = cx.theme();
    let hotkeys: Vec<_> = config
        .bindings
        .iter()
        .filter(|binding| matches!(&binding.action, Action::MoveToZone { zone } if zone == name))
        .map(|binding| {
            h_flex()
                .gap_0p5()
                .children(hotkey_keys(&binding.hotkey).map(Kbd::label))
        })
        .collect();
    let kind = if custom {
        Tag::primary().outline().child("Custom")
    } else {
        Tag::secondary().child("Built-in")
    };
    v_flex()
        .w(px(232.))
        .gap_2()
        .p_3()
        .rounded(theme.radius_lg)
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .child(zone_preview(
            rect_for_zone(name, PREVIEW_AREA, &config.zones),
            1.3,
            cx,
        ))
        .child(
            h_flex()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .text_sm()
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .child(name.to_string()),
                )
                .child(kind),
        )
        .child(if hotkeys.is_empty() {
            div()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child("No hotkey")
        } else {
            v_flex().gap_1().children(hotkeys)
        })
        .when(custom, |card| {
            let name = name.to_string();
            let removed = name.clone();
            card.child(
                h_flex()
                    .gap_1()
                    .child(
                        Button::new(("edit-zone", index))
                            .ghost()
                            .small()
                            .label("Edit")
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.open_zone_form(Some(name.clone()), window, cx);
                            })),
                    )
                    .child(
                        Button::new(("remove-zone", index))
                            .ghost()
                            .small()
                            .icon(IconName::Delete)
                            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                                this.apply_or_notify(Edit::RemoveZone(removed.clone()), window, cx);
                            })),
                    ),
            )
        })
}
