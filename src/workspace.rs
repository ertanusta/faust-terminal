//! Tabs and the terminal grid in each tab.
use crate::{sessions::Session, sprite::COLORS};
use serde::Serialize;

pub const MAX_PANES: usize = 6;
const MAX_NAME: usize = 40;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Tab { pub id: u32, pub panes: Vec<u32>, pub name: Option<String>, pub color: u8 }

#[derive(Serialize, Clone, Debug, Default)]
pub struct Workspace { pub tabs: Vec<Tab>, pub active: u32, #[serde(skip)] last_id: u32 }

impl Workspace {
    pub fn new_tab(&mut self) -> u32 {
        let (tab, pane) = (self.next(), self.next());
        // The first color that the fewest tabs have.
        let color = (0..COLORS as u8).min_by_key(|c| self.tabs.iter().filter(|t| t.color == *c).count()).unwrap_or(0);
        self.tabs.push(Tab { id: tab, panes: vec![pane], name: None, color });
        self.active = tab;
        pane
    }
    pub fn split(&mut self, tab: u32) -> Option<u32> {
        let pane = self.last_id + 1;
        let t = self.tabs.iter_mut().find(|t| t.id == tab && t.panes.len() < MAX_PANES)?;
        t.panes.push(pane);
        self.last_id = pane;
        Some(pane)
    }
    pub fn close(&mut self, pane: u32) {
        let Some(i) = self.tabs.iter().position(|t| t.panes.contains(&pane)) else { return };
        self.tabs[i].panes.retain(|p| *p != pane);
        if !self.tabs[i].panes.is_empty() {
            return;
        }
        let gone = self.tabs.remove(i).id;
        if self.active == gone {
            let near = self.tabs.get(i.saturating_sub(1));
            self.active = near.map_or(0, |t| t.id);
        }
    }
    /// An empty name removes the name.
    pub fn rename(&mut self, tab: u32, name: &str) {
        let name: String = name.trim().chars().take(MAX_NAME).collect();
        if let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab) {
            t.name = (!name.is_empty()).then_some(name);
        }
    }

    /// Gives every session the name and color of its tab. An unnamed tab goes by its number, and
    /// sessions in the same grid get their place in it.
    pub fn label(&self, sessions: &mut [Session]) {
        let panes: Vec<u32> = sessions.iter().map(|s| s.pane).collect();
        for s in sessions {
            let Some((i, tab)) = self.tabs.iter().enumerate().find(|(_, t)| t.panes.contains(&s.pane)) else { continue };
            s.color = tab.color;
            s.tab = tab.name.clone().unwrap_or_else(|| format!("Tab {}", i + 1));
            if panes.iter().filter(|p| tab.panes.contains(p)).count() > 1 {
                let place = tab.panes.iter().position(|p| *p == s.pane).unwrap_or(0) + 1;
                s.tab += &format!(" ({place})");
            }
        }
    }

    pub fn activate(&mut self, tab: u32) {
        if self.tabs.iter().any(|t| t.id == tab) {
            self.active = tab;
        }
    }

    fn next(&mut self) -> u32 {
        self.last_id += 1;
        self.last_id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_tab_becomes_active_with_one_pane() {
        let mut w = Workspace::default();
        let pane = w.new_tab();
        assert_eq!(w.tabs.len(), 1);
        assert_eq!(w.tabs[0].panes, vec![pane]);
        assert_eq!(w.active, w.tabs[0].id);
    }

    #[test]
    fn split_stops_at_six_panes() {
        let mut w = Workspace::default();
        w.new_tab();
        let tab = w.active;
        for _ in 1..MAX_PANES { assert!(w.split(tab).is_some()); }
        assert_eq!(w.split(tab), None);
        assert_eq!(w.tabs[0].panes.len(), 6);
    }

    #[test]
    fn closing_last_pane_removes_tab_and_activates_neighbour() {
        let mut w = Workspace::default();
        w.new_tab();
        let first = w.active;
        let pane = w.new_tab();
        w.close(pane);
        assert_eq!(w.tabs.len(), 1);
        assert_eq!(w.active, first);
    }

    #[test]
    fn tabs_can_be_named_and_an_empty_name_clears_it() {
        let mut w = Workspace::default();
        w.new_tab();
        let tab = w.active;
        w.rename(tab, "  server  ");
        assert_eq!(w.tabs[0].name.as_deref(), Some("server"));
        w.rename(tab, &"é".repeat(60));
        assert_eq!(w.tabs[0].name.as_ref().unwrap().chars().count(), 40);
        w.rename(tab, "   ");
        assert_eq!(w.tabs[0].name, None);
    }

    #[test]
    fn tabs_get_different_colors_and_keep_them() {
        let mut w = Workspace::default();
        let panes: Vec<u32> = (0..COLORS).map(|_| w.new_tab()).collect();
        let colors = |w: &Workspace| w.tabs.iter().map(|t| t.color).collect::<Vec<_>>();
        assert_eq!(colors(&w), (0..COLORS as u8).collect::<Vec<_>>());
        // The color of a closed tab goes to the next new one; the others keep theirs.
        w.close(panes[2]);
        w.new_tab();
        assert_eq!(colors(&w), [0, 1, 3, 4, 5, 2]);
        w.new_tab();
        assert_eq!(w.tabs[6].color, 0);
    }

    #[test]
    fn sessions_are_called_by_their_tab() {
        let mut w = Workspace::default();
        let (a, b) = (w.new_tab(), w.new_tab());
        let c = w.split(w.active).unwrap();
        w.rename(w.tabs[0].id, "api");
        let mut list = [a, b, c].map(|pane| Session { pane, ..Default::default() });
        w.label(&mut list);
        assert_eq!(list.each_ref().map(|s| (s.tab.as_str(), s.color)), [("api", 0), ("Tab 2 (1)", 1), ("Tab 2 (2)", 1)]);
        w.label(&mut list[..2]);
        assert_eq!(list[1].tab, "Tab 2");
    }

    #[test]
    fn activate_ignores_unknown_tab() {
        let mut w = Workspace::default();
        w.new_tab();
        let tab = w.active;
        w.activate(999);
        assert_eq!(w.active, tab);
    }
}
