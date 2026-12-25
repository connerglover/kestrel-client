//! Tells screen readers what is in the window, and does what they ask for.
use accesskit::{
    Action, ActionData, ActionRequest, Node, NodeId, Rect, Role as Kind, TreeId, TreeInfo,
    TreeUpdate,
};
use kestrel_interface::{
    Ui,
    ui::{Press, Role},
};
use std::collections::BTreeSet;

const WINDOW: NodeId = NodeId(u64::MAX);

/// The page as it is now. `dpi` is how many pixels a point has.
pub fn page(ui: &Ui, dpi: f32) -> TreeUpdate {
    let mut seen = BTreeSet::from([WINDOW.0]);
    let mut nodes = Vec::new();
    for one in ui.spoken() {
        if !seen.insert(one.key) {
            continue;
        }
        let mut node = Node::new(match one.role {
            Role::Text => Kind::Label,
            Role::Button => Kind::Button,
            Role::Field => Kind::TextInput,
            Role::Slider => Kind::Slider,
        });
        if one.role == Role::Text {
            node.set_value(one.words);
        } else {
            node.set_label(one.words);
            if !one.value.is_empty() {
                node.set_value(one.value);
            }
            node.add_action(Action::Focus);
        }
        match one.role {
            Role::Text => {}
            Role::Button => node.add_action(Action::Click),
            Role::Field => node.add_action(Action::SetValue),
            Role::Slider => {
                node.add_action(Action::Increment);
                node.add_action(Action::Decrement);
            }
        }
        if one.disabled {
            node.set_disabled();
        }
        let a = one.area;
        let [x, y, right, low] = [a.x, a.y, a.x + a.w, a.y + a.h].map(|n| f64::from(n * dpi));
        node.set_bounds(Rect::new(x, y, right, low));
        nodes.push((NodeId(one.key), node));
    }
    let mut window = Node::new(Kind::Window);
    window.set_label("Kestrel");
    window.set_children(nodes.iter().map(|n| n.0).collect::<Vec<_>>());
    let focus = ui.focus().map(NodeId);
    let focus = focus.filter(|f| nodes.iter().any(|n| n.0 == *f));
    nodes.push((WINDOW, window));
    TreeUpdate {
        nodes,
        tree: Some(TreeInfo::new(WINDOW)),
        tree_id: TreeId::ROOT,
        focus: focus.unwrap_or(WINDOW),
    }
}

pub fn act(ui: &mut Ui, asked: ActionRequest) {
    let key = asked.target_node.0;
    // It may be gone by now.
    let Some(role) = { ui.spoken().into_iter() }.find_map(|s| (s.key == key).then_some(s.role))
    else {
        return;
    };
    ui.focus_on(key);
    if ui.focus() != Some(key) {
        return;
    }
    match (asked.action, role, asked.data) {
        (Action::Click, Role::Button, _) => ui.press(Press::Enter),
        (Action::Increment, Role::Slider, _) => ui.press(Press::Right { select: false }),
        (Action::Decrement, Role::Slider, _) => ui.press(Press::Left { select: false }),
        (Action::SetValue, Role::Field, Some(ActionData::Value(text))) => {
            ui.press(Press::SelectAll);
            if text.is_empty() {
                ui.press(Press::Delete);
            } else {
                ui.insert(&text);
            }
        }
        _ => {}
    }
}
