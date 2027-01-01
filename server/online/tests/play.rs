//! Two players, the server and a stand-in for Mojang, all on this computer.
use kestrel_online::{Online, talk};
use kestrel_online_server::Server;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const WREN: &str = "0123456789abcdef0123456789abcdef";
const FINCH: &str = "fedcba9876543210fedcba9876543210";
const KEY: &str = "a key that only the store and the server know";
type Told = Arc<Mutex<HashMap<String, String>>>;

/// Says who joined with which proof, as Mojang does.
fn mojang(told: Told) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/hasJoined", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
            let first = lines.next().unwrap().unwrap();
            while lines.next().is_some_and(|l| !l.unwrap().is_empty()) {}
            let query = first.split(['?', ' ']).nth(2).unwrap().to_string();
            let (name, proof) = query.split_once("&serverId=").unwrap();
            let name = name.trim_start_matches("username=");
            let id = if name == "Wren" { WREN } else { FINCH };
            let right = told.lock().unwrap().get(name).is_some_and(|p| p == proof);
            let body = if right {
                json!({"id": id, "name": name, "properties": []}).to_string()
            } else {
                String::new()
            };
            let code = if right { "200 OK" } else { "204 No Content" };
            let head = format!("HTTP/1.1 {code}\r\nConnection: close\r\nContent-Length: ");
            write!(stream, "{head}{}\r\n\r\n{body}", body.len()).unwrap();
        }
    });
    url
}
struct One {
    online: Online,
    name: &'static str,
    told: Told,
    start: Instant,
}
impl One {
    fn new(folder: &Path, name: &'static str, address: &str, told: &Told) -> Self {
        let folder = folder.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        Self {
            online: Online::with(&folder, Some(address.into())),
            name,
            told: told.clone(),
            start: Instant::now(),
        }
    }
    fn turn(&mut self) {
        let now = self.start.elapsed().as_secs_f64();
        self.online.tick(now, self.name, true);
        if let Some(proof) = self.online.join() {
            self.told.lock().unwrap().insert(self.name.into(), proof);
            self.online.joined(true);
        }
    }
}
#[track_caller]
fn until(all: &mut [&mut One], what: &str, done: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let start = Instant::now();
    loop {
        for one in all.iter_mut() {
            one.turn();
        }
        let data: Vec<_> = all.iter().map(|o| o.online.data()).collect();
        if done(&data) {
            return data;
        }
        assert!(start.elapsed().as_secs() < 20, "{what}: {data:#?}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn two_players_meet_and_one_leaves_for_good() {
    let dir = tempfile::tempdir().unwrap();
    let (dir, told) = (dir.path(), Told::default());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("ws://{}", listener.local_addr().unwrap());
    let file = dir.join("all.json");
    let server = Server::new(&file, &address, &mojang(told.clone()), Some(KEY.into())).unwrap();
    std::thread::spawn(move || server.run(listener));

    let mut wren = One::new(dir, "Wren", &address, &told);
    let mut finch = One::new(dir, "Finch", &address, &told);
    // Off at first, and then nothing is asked.
    for _ in 0..5 {
        wren.turn();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(wren.online.data()["state"], "off");
    assert!(told.lock().unwrap().is_empty() && !file.exists());

    wren.online.press("on", "");
    finch.online.press("on", "");
    let mut both = [&mut wren, &mut finch];
    until(&mut both, "both get in", |d| {
        d.iter().all(|d| d["state"] == "on")
    });

    both[0].online.press("befriend", "finch");
    until(&mut both, "asked", |d| d[1]["asks"][0]["name"] == "Wren");
    both[1].online.press("accept", WREN);
    until(&mut both, "friends", |d| {
        d[0]["friends"][0]["online"] == true && d[1]["friends"][0]["name"] == "Wren"
    });
    // Where Wren is stays hidden until they want it seen.
    both[0].online.at("mc.hypixel.net");
    both[0].online.press("invite", FINCH);
    let d = until(&mut both, "invited", |d| {
        d[1]["invites"][0]["name"] == "Wren"
    });
    assert_eq!(d[1]["friends"][0]["place"], "");
    both[0].online.press("place", "");
    until(&mut both, "place", |d| {
        d[1]["friends"][0]["place"] == "Hypixel"
    });
    both[1].online.press("come", WREN);
    until(&mut both, "party", |d| {
        d[0]["party"].as_array().unwrap().len() == 2 && d[0]["leads"] == true
    });
    // Only addresses that others can reach go to the party.
    both[0].online.at("192.168.0.2");
    both[0].online.at("play.example.net");
    let d = until(&mut both, "went", |d| !d[1]["went"].is_null());
    assert_eq!(
        d[1]["went"],
        json!({"name": "Wren", "place": "play.example.net"})
    );
    let there = both[1].online.press("follow", "");
    assert_eq!(there.as_deref(), Some("play.example.net"));

    // A look, and what somebody nearby sees of it.
    both[0].online.press("cape", "night");
    both[0].online.press("hat", "a hat that nobody made");
    both[1].online.near(&[WREN.into()]);
    let start = Instant::now();
    let worn = loop {
        both.iter_mut().for_each(|o| o.turn());
        if let Some((look, _)) = both[1].online.look(WREN) {
            break look;
        }
        assert!(start.elapsed().as_secs() < 20);
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!((&*worn.cape, &*worn.hat), ("night", ""));
    // The icon is by both names, until Wren hides theirs.
    assert!(both[0].online.icon(WREN) && both[1].online.icon(WREN));
    both[0].online.press("icon", "");
    let start = Instant::now();
    while both[1].online.icon(WREN) {
        both.iter_mut().for_each(|o| o.turn());
        assert!(start.elapsed().as_secs() < 20);
    }
    assert!(!both[0].online.icon(WREN));
    both[0].online.press("emote", "wave");
    until(&mut both, "waits a moment", |_| true);
    let start = Instant::now();
    while both[1].online.look(WREN).unwrap().1.is_none() {
        both.iter_mut().for_each(|o| o.turn());
        assert!(start.elapsed().as_secs() < 20);
    }

    // On the disk stands what the page promises, and nothing else.
    std::thread::sleep(Duration::from_millis(1500));
    let all: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    let fields: Vec<_> = all[WREN].as_object().unwrap().keys().cloned().collect();
    assert_eq!(
        fields,
        ["asks", "blocked", "friends", "look", "name", "open"]
    );

    // The store sells a hat and a friend sees it. Somebody without its key sells nothing.
    assert!(!sell(&address, "a wrong key", &["hat_nest"]));
    both[0].online.press("hat", "hat_nest");
    assert_eq!(both[0].online.data()["look"]["hat"], "");
    assert!(sell(
        &address,
        KEY,
        &["hat_nest", "emote_cheer", "menu_pet_bat"]
    ));
    until(&mut both, "sold", |d| {
        d[0]["own"].as_array().unwrap().len() > d[1]["own"].as_array().unwrap().len()
    });
    assert_eq!(both[0].online.bought().unwrap().len(), 3);
    assert!(both[0].online.bought().is_none());
    both[0].online.press("hat", "hat_nest");
    both[0].online.press("emote", "emote_cheer");
    // It isn't Finch's.
    both[1].online.press("hat", "hat_nest");
    let sees = |both: &mut [&mut One], hat: &str| {
        let start = Instant::now();
        while both[1].online.look(WREN).is_none_or(|(l, _)| l.hat != hat) {
            both.iter_mut().for_each(|o| o.turn());
            assert!(start.elapsed().as_secs() < 20, "{hat}");
        }
    };
    sees(&mut both, "hat_nest");
    assert_eq!(both[1].online.data()["look"]["hat"], "");
    // The money went back.
    assert!(sell(&address, KEY, &["menu_pet_bat"]));
    sees(&mut both, "");

    both[0].online.press("delete", "");
    until(&mut both, "deleted", |d| {
        d[0]["state"] == "off" && d[1]["friends"] == json!([])
    });
    let kept = std::fs::read_to_string(&file).unwrap();
    assert!(!kept.contains(WREN) && !kept.contains("Wren") && kept.contains(FINCH));
    // What was bought belongs to the store, and stays.
    let owned = std::fs::read_to_string(dir.join("owned.json")).unwrap();
    assert!(owned.contains(WREN) && owned.contains("menu_pet_bat") && !owned.contains("hat_nest"));
    let left = both[1].online.look(WREN);
    assert!(left.is_none_or(|(look, _)| look == talk::Look::default()));
}
/// What the store's worker does after a payment.
fn sell(address: &str, key: &str, items: &[&str]) -> bool {
    let (mut socket, _) = tungstenite::connect(address).unwrap();
    socket.read().unwrap();
    let ask = json!({"say": "owns", "key": key, "id": WREN, "items": items});
    socket
        .send(tungstenite::Message::text(ask.to_string()))
        .unwrap();
    let answer = socket.read().ok().and_then(|m| m.into_text().ok());
    answer.is_some_and(|t| t.contains("owned"))
}
#[test]
fn nobody_gets_in_with_the_name_of_someone_else() {
    let dir = tempfile::tempdir().unwrap();
    let told = Told::default();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("ws://{}", listener.local_addr().unwrap());
    // It thinks it is reached under another address, as if somebody passed the connection on.
    let file = dir.path().join("all.json");
    let server = Server::new(
        &file,
        "wss://real.example",
        &mojang(told.clone()),
        Some(KEY.into()),
    )
    .unwrap();
    std::thread::spawn(move || server.run(listener));
    let mut wren = One::new(dir.path(), "Wren", &address, &told);
    wren.online.press("on", "");
    let d = until(&mut [&mut wren], "refused", |d| d[0]["state"] == "lost");
    assert_eq!(d[0]["why"], "Mojang didn’t confirm who you are.");
}
#[test]
fn addresses_at_home_stay_at_home() {
    for a in ["mc.hypixel.net", "play.example.net:25570", "93.184.216.34"] {
        assert!(talk::is_public(a), "{a}");
    }
    let home = "localhost 127.0.0.1:4 10.0.0.2 192.168.1.4:25565 nas.local 100.64.0.1 a.b:0 a.b/c a\n.b ::1";
    for a in home.split(' ') {
        assert!(!talk::is_public(a), "{a}");
    }
}
