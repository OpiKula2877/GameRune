use gamerune_net::store::{SavedServer, Store};
use gamerune_proto::SecretKey;

#[test]
fn the_device_key_survives_a_restart_and_is_not_readable() {
    let dir = tempfile::tempdir().unwrap();
    let key = Store::open(dir.path()).unwrap().device_key().unwrap();
    assert_eq!(
        Store::open(dir.path())
            .unwrap()
            .device_key()
            .unwrap()
            .to_bytes(),
        key.to_bytes()
    );
    for f in std::fs::read_dir(dir.path()).unwrap() {
        let bytes = std::fs::read(f.unwrap().path()).unwrap();
        assert!(!bytes.windows(32).any(|w| w == key.to_bytes()));
    }
}

#[test]
fn a_damaged_key_file_is_set_aside() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("device.key"), b"nonsense").unwrap();
    assert!(Store::open(dir.path()).unwrap().device_key().is_ok());
    assert_eq!(
        std::fs::read(dir.path().join("device.key.bad")).unwrap(),
        b"nonsense"
    );
}

#[test]
fn lists_and_settings_are_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let id = SecretKey::from_bytes(&[5; 32]).public();
    let s = Store::open(dir.path()).unwrap();
    let mut servers = vec![SavedServer {
        host: id,
        name: "Řádní hoši".into(),
        relay: None,
        last_seen_ms: 5,
        look: 2,
    }];
    s.save("servers", &servers).unwrap();
    servers[0].last_seen_ms = 6;
    s.save("servers", &servers).unwrap();
    let again: Vec<SavedServer> = Store::open(dir.path()).unwrap().load("servers");
    assert_eq!(again, servers);
}

#[test]
fn missing_or_damaged_lists_are_empty() {
    let dir = tempfile::tempdir().unwrap();
    let s = Store::open(dir.path()).unwrap();
    assert!(s.load::<Vec<SavedServer>>("servers").is_empty());
    std::fs::write(dir.path().join("servers.json"), b"[{").unwrap();
    assert!(s.load::<Vec<SavedServer>>("servers").is_empty());
}
