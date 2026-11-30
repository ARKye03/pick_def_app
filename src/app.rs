use crate::desktop_entries::DesktopEntryManager;
use crate::mimetype_manager::MimeApps;
use crate::model::{Checks, visible_apps};
use gpui_linux_look_and_feel::{
    ActionRow, EmptyState, SelectionChanged, SelectionMode, SidebarList, Toast, ToggleChip,
    gpui::{
        AppContext as _, Context, Entity, ImageSource, InteractiveElement as _, IntoElement,
        Modifiers, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
        Styled as _, Window, div, prelude::FluentBuilder as _,
    },
    gpui_component::{
        ActiveTheme as _, Disableable as _,
        button::{Button, ButtonVariants as _},
        checkbox::Checkbox,
        h_flex,
        input::{InputEvent, InputState},
        v_flex,
    },
    toast,
};
use std::collections::HashSet;

pub struct PickDefApp {
    pub desktop: DesktopEntryManager,
    pub mime: MimeApps,
    pub search: Entity<InputState>,
    pub enabled: HashSet<String>,
    pub visible: Vec<String>,
    pub selected: Option<String>,
    pub checks: Checks,
    pub list: Entity<SidebarList>,
}

impl PickDefApp {
    pub fn new(
        desktop: DesktopEntryManager,
        mime: MimeApps,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search apps…"));
        cx.subscribe(&search, |this, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                this.refilter(cx);
            }
        })
        .detach();
        let list = cx.new(|_| SidebarList::new(vec![], SelectionMode::Single));
        cx.subscribe(&list, |this, _, e: &SelectionChanged, cx| {
            this.selected = e.0.first().and_then(|&ix| this.visible.get(ix)).cloned();
            this.checks.select(this.selected.as_deref());
            cx.notify();
        })
        .detach();
        let mut app = Self {
            enabled: desktop.main_types().into_iter().collect(),
            desktop,
            mime,
            search,
            visible: vec![],
            selected: None,
            checks: Checks::default(),
            list,
        };
        app.refilter(cx);
        app
    }

    // SidebarList selection is index-based and set_rows keeps stale indices,
    // so the selected app is re-clicked at its new index or the list is cleared.
    pub fn refilter(&mut self, cx: &mut Context<Self>) {
        let query = self.search.read(cx).value();
        let shown = visible_apps(&self.desktop.apps(), &query, &self.enabled);
        let rows: Vec<(Option<ImageSource>, SharedString)> = shown
            .iter()
            .map(|a| (None, a.name.clone().into()))
            .collect();
        let new: Vec<String> = shown.iter().map(|a| a.id.clone()).collect();
        let keep = selected_index(&new, self.selected.as_deref());
        self.list.update(cx, |list, cx| match keep {
            Some(j) => {
                list.set_rows(rows, cx);
                list.click(j, Modifiers::default(), cx);
            }
            None => {
                list.set_rows(vec![], cx);
                list.set_rows(rows, cx);
            }
        });
        self.visible = new;
        cx.notify();
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.selected.clone() else {
            return;
        };
        let mimes: Vec<String> = self.checks.checked().iter().cloned().collect();
        if mimes.is_empty() {
            return;
        }
        match self.mime.set_defaults(&mimes, &id) {
            Ok(()) => {
                let name = self
                    .desktop
                    .get(&id)
                    .map_or(id.as_str(), |a| a.name.as_str());
                let message = applied_message(name, mimes.len());
                self.checks.set_all(&mimes, false);
                toast(window, cx, Toast::new(message));
            }
            Err(e) => {
                let mut failure = Toast::new(e.to_string());
                failure.timeout = None;
                toast(window, cx, failure);
            }
        }
        cx.notify();
    }
}

fn applied_message(name: &str, n: usize) -> String {
    let noun = if n == 1 { "type" } else { "types" };
    format!("{name} is now default for {n} {noun}")
}

/// Text for the trailing label and whether it is the muted "already this app" state.
fn current_label<'a>(
    current: Option<&str>,
    selected: &str,
    name_of: impl Fn(&str) -> Option<&'a str>,
) -> (String, bool) {
    match current {
        None => ("not set (system picks)".into(), false),
        Some(id) => {
            let name = name_of(id).unwrap_or(id);
            if id == selected {
                (format!("now: {name} ✓"), true)
            } else {
                (format!("now: {name}"), false)
            }
        }
    }
}

fn selected_index(visible: &[String], selected: Option<&str>) -> Option<usize> {
    selected.and_then(|s| visible.iter().position(|id| id == s))
}

impl Render for PickDefApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let chips = self.desktop.main_types().into_iter().map(|t| {
            let this = this.clone();
            ToggleChip::new(SharedString::from(format!("chip-{t}")), t.clone())
                .selected(self.enabled.contains(&t))
                .on_toggle(move |on, _, cx| {
                    this.update(cx, |app, cx| {
                        if on {
                            app.enabled.insert(t.clone());
                        } else {
                            app.enabled.remove(&t);
                        }
                        app.refilter(cx);
                    })
                })
        });
        v_flex()
            .h_full()
            .child(h_flex().flex_wrap().gap_1().p_2().children(chips))
            .child(v_flex().flex_1().min_h_0().child(self.list.clone()))
    }
}

pub struct PickDefContent {
    app: Entity<PickDefApp>,
}

impl PickDefContent {
    pub fn new(app: Entity<PickDefApp>, cx: &mut Context<Self>) -> Self {
        cx.observe(&app, |_, _, cx| cx.notify()).detach();
        Self { app }
    }
}

impl Render for PickDefContent {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.app.read(cx);
        let Some((id, entry)) = app
            .selected
            .as_deref()
            .and_then(|id| Some((id, app.desktop.get(id)?)))
        else {
            return v_flex()
                .size_full()
                .justify_center()
                .child(
                    EmptyState::new("No application selected")
                        .description("Pick an app on the left to see the file types it can open."),
                )
                .into_any_element();
        };

        let muted = cx.theme().muted_foreground;
        let rows = entry.mimetypes.iter().enumerate().map(|(ix, mime)| {
            let current = app.mime.default_for(mime, |i| app.desktop.is_installed(i));
            let (text, is_current) = current_label(current.as_deref(), id, |i| {
                app.desktop.get(i).map(|a| a.name.as_str())
            });
            let (entity, mime) = (self.app.clone(), mime.clone());
            h_flex()
                .justify_between()
                .items_center()
                .gap_4()
                .child(
                    Checkbox::new(("mime", ix))
                        .label(mime.clone())
                        .checked(app.checks.checked().contains(&mime))
                        .on_change(move |on, _, cx| {
                            entity.update(cx, |app, cx| {
                                app.checks.toggle(&mime, *on);
                                cx.notify();
                            })
                        }),
                )
                .child(
                    div()
                        .text_sm()
                        .when(is_current, |d| d.text_color(muted))
                        .child(text),
                )
        });

        let all_checked = entry
            .mimetypes
            .iter()
            .all(|m| app.checks.checked().contains(m));
        let (toggle_label, mimes) = (
            if all_checked {
                "Select none"
            } else {
                "Select all"
            },
            entry.mimetypes.clone(),
        );
        let (select, apply) = (self.app.clone(), self.app.clone());
        let primary = Button::new("apply")
            .primary()
            .label("Set default")
            .disabled(app.checks.checked().is_empty())
            .on_click(move |_, window, cx| apply.update(cx, |app, cx| app.apply(window, cx)));
        let secondary = Button::new("select-all")
            .label(toggle_label)
            .on_click(move |_, _, cx| {
                select.update(cx, |app, cx| {
                    app.checks.set_all(&mimes, !all_checked);
                    cx.notify();
                })
            });

        v_flex()
            .size_full()
            .p_4()
            .gap_4()
            .child(
                v_flex()
                    .id("mime-list")
                    .flex_1()
                    .min_h_0()
                    .gap_2()
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(ActionRow::new(primary).secondary(secondary))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    fn lookup(id: &str) -> Option<&'static str> {
        (id == "a.desktop").then_some("Alpha")
    }

    #[test]
    fn current_label_covers_every_state() {
        let l = |cur| current_label(cur, "a.desktop", lookup);
        assert_eq!(l(None), ("not set (system picks)".to_string(), false));
        assert_eq!(l(Some("b.desktop")), ("now: b.desktop".to_string(), false));
        assert_eq!(l(Some("a.desktop")), ("now: Alpha ✓".to_string(), true));
        let other = current_label(Some("a.desktop"), "c.desktop", lookup);
        assert_eq!(other, ("now: Alpha".to_string(), false));
    }

    #[test]
    fn applied_message_pluralizes() {
        assert_eq!(
            applied_message("Alpha", 1),
            "Alpha is now default for 1 type"
        );
        assert_eq!(
            applied_message("Alpha", 3),
            "Alpha is now default for 3 types"
        );
    }

    #[test]
    fn selected_index_finds_app_at_new_position() {
        let v = ids(&["a.desktop", "b.desktop", "c.desktop"]);
        assert_eq!(selected_index(&v, Some("c.desktop")), Some(2));
    }

    #[test]
    fn selected_index_none_when_filtered_out_or_unselected() {
        let v = ids(&["a.desktop"]);
        assert_eq!(selected_index(&v, Some("b.desktop")), None);
        assert_eq!(selected_index(&v, None), None);
    }
}
