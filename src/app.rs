use crate::desktop_entries::DesktopEntryManager;
use crate::mimetype_manager::MimeApps;
use crate::model::{Checks, visible_apps};
use gpui_linux_look_and_feel::{
    SelectionChanged, SelectionMode, SidebarList, ToggleChip,
    gpui::{
        AppContext as _, Context, Entity, ImageSource, IntoElement, Modifiers, ParentElement as _,
        Render, SharedString, Styled as _, Window,
    },
    gpui_component::{
        h_flex,
        input::{InputEvent, InputState},
        v_flex,
    },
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

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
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
