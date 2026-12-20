//! A detached tool remembers nearby panels, never serialized tree indices.
//! Indices change when a user drags, splits or closes another panel.
use super::*;
use egui_dock::{Split, TabIndex};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Home {
    pub panel: Panel,
    neighbors: Vec<Panel>,
    split: Option<Divider>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Divider {
    vertical: bool,
    first: bool,
    fraction: f32,
}

fn contains(parent: NodeIndex, mut node: NodeIndex) -> bool {
    while node.level() > parent.level() {
        node = node.parent().unwrap();
    }
    node == parent
}

impl Home {
    pub fn capture(dock: &DockState<Panel>, panel: Panel) -> Option<Self> {
        let path = dock.find_tab(&panel)?;
        let tree = dock.main_surface();
        let tabs = tree[path.node].tabs()?;
        if tabs.len() > 1 {
            return Some(Self {
                panel,
                neighbors: tabs.to_vec(),
                split: None,
            });
        }
        let parent = path.node.parent()?;
        let first = path.node.is_left();
        let sibling = if first { parent.right() } else { parent.left() };
        let (vertical, fraction) = match &tree[parent] {
            Node::Vertical(split) => (true, split.fraction),
            Node::Horizontal(split) => (false, split.fraction),
            _ => return None,
        };
        let neighbors = dock
            .iter_all_tabs()
            .filter_map(|(at, p)| contains(sibling, at.node).then_some(*p))
            .collect();
        Some(Self {
            panel,
            neighbors,
            split: Some(Divider {
                vertical,
                first,
                fraction,
            }),
        })
    }

    /// Fall back to the usual dock if its former neighbors are all gone.
    /// The serialized hint is optional and never supplies indices to egui.
    pub fn insert(self, dock: &mut DockState<Panel>) -> Option<()> {
        if self.neighbors.len() > Panel::ALL.len() || dock.find_tab(&self.panel).is_some() {
            return None;
        }
        if let Some(split) = self.split {
            if !(0.0..=1.0).contains(&split.fraction) {
                return None;
            }
            let mut nodes = self
                .neighbors
                .iter()
                .filter_map(|p| dock.find_tab(p).map(|path| path.node));
            let mut sibling = nodes.next()?;
            for n in nodes {
                while !contains(sibling, n) {
                    sibling = sibling.parent()?;
                }
            }
            let side = match (split.vertical, split.first) {
                (true, true) => Split::Above,
                (true, false) => Split::Below,
                (false, true) => Split::Left,
                (false, false) => Split::Right,
            };
            dock.main_surface_mut()
                .split_tabs(sibling, side, split.fraction, vec![self.panel]);
        } else {
            let slot = self.neighbors.iter().position(|p| *p == self.panel)?;
            let (n, path) = self
                .neighbors
                .iter()
                .enumerate()
                .filter_map(|(n, p)| dock.find_tab(p).map(|path| (n, path)))
                .min_by_key(|(n, _)| n.abs_diff(slot))?;
            let at = TabIndex(path.tab.0 + usize::from(n < slot));
            dock.main_surface_mut()[path.node].insert_tab(at, self.panel);
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_returns_to_its_original_tab_or_split_after_reopening() {
        let profile = crate::test_profile();
        let file = profile.path().join("workspace.json");
        for panel in Panel::ALL {
            let mut layout = DevelopLayout::load(file.clone());
            layout.reset();
            layout.focus(panel);
            let original = Document::capture(&layout.dock, &[]);
            layout.toggle_floating(panel);
            layout.save(true).unwrap();
            let mut restored = DevelopLayout::load(file.clone());
            restored.toggle_floating(panel);
            assert_eq!(
                Document::capture(&restored.dock, &[]),
                original,
                "{panel:?}"
            );
        }
    }

    #[test]
    fn a_closed_neighbor_does_not_block_redocking() {
        let mut dock = DevelopLayout::default_dock();
        let home = Home::capture(&dock, Panel::Video).unwrap();
        for panel in [Panel::Video, Panel::Profiler, Panel::Watchpoints] {
            dock.remove_tab(dock.find_tab(&panel).unwrap());
        }
        home.insert(&mut dock).unwrap();
        let video = dock.find_tab(&Panel::Video).unwrap();
        let events = dock.find_tab(&Panel::Events).unwrap();
        assert_eq!(video.node, events.node);
        assert_eq!(video.tab.0, events.tab.0 + 1);
    }
}
