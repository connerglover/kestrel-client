//! Every text that these theme files can show, for tools/phrases.py.
use kestrel_interface::{
    Value,
    syntax::{Action, Expr, Item},
};
use std::collections::BTreeSet;

type Out = BTreeSet<String>;

/// All forms that a value can take. What isn't written in the theme becomes {}.
fn forms(e: &Expr) -> Vec<String> {
    match e {
        Expr::Lit(Value::Text(t)) => vec![t.to_string()],
        Expr::Bin("+", a, b) => {
            let (a, b) = (forms(a), forms(b));
            let all = a
                .iter()
                .flat_map(|a| b.iter().map(move |b| format!("{a}{b}")));
            all.take(200).collect()
        }
        Expr::If(_, a, b) => [forms(a), forms(b)].concat(),
        _ => vec!["{}".into()],
    }
}
fn value(e: &Expr, out: &mut Out) {
    match e {
        Expr::List(all) | Expr::Call(_, all) => all.iter().for_each(|e| value(e, out)),
        Expr::Field(of, _) => value(of, out),
        Expr::Bin("+", ..) | Expr::Lit(_) => out.extend(forms(e)),
        Expr::If(_, a, b) => {
            value(a, out);
            value(b, out);
        }
        _ => {}
    }
    // Lists and choices inside of sums.
    if let Expr::Bin("+", a, b) = e {
        for side in [a, b] {
            if !matches!(**side, Expr::Lit(_) | Expr::If(..) | Expr::Bin(..)) {
                value(side, out);
            }
        }
    }
}
fn actions(all: &[Action], out: &mut Out) {
    for a in all {
        match a {
            Action::Set(_, e, _) => value(e, out),
            Action::If(_, a, b) => {
                actions(a, out);
                actions(b, out);
            }
            Action::Call(..) => {}
        }
    }
}
fn items(all: &[Item], out: &mut Out) {
    for item in all {
        match item {
            Item::Prop("text" | "label" | "placeholder", e, _) | Item::Let(_, e) => value(e, out),
            Item::Node(n) => items(&n.items, out),
            Item::Part(_, args, _) => args.iter().for_each(|e| value(e, out)),
            Item::If(_, a, b) => {
                items(a, out);
                items(b, out);
            }
            Item::Each(_, e, inner, _) => {
                value(e, out);
                items(inner, out);
            }
            Item::On(_, all) => actions(all, out),
            _ => {}
        }
    }
}

fn main() {
    let mut out = Out::new();
    for path in std::env::args().skip(1) {
        let source = std::fs::read_to_string(&path).expect("a theme file");
        let file = kestrel_interface::syntax::read(&source).expect("a theme");
        file.states.iter().for_each(|s| value(&s.first, &mut out));
        file.lets.iter().for_each(|l| value(&l.1, &mut out));
        file.parts.iter().for_each(|p| items(&p.items, &mut out));
        file.screens.iter().for_each(|s| items(&s.1, &mut out));
    }
    for text in out {
        println!("{}", text.replace('\n', "\\n"));
    }
}
