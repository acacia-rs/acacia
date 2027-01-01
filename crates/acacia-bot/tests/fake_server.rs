//! An idle bot joining a replayed BDS session (acacia-testserver), checked against the vanilla join
//! timeline (docs/research: vanilla-capture-2026-10-01, blob-cache).
//! `FAKE_CAPTURE=<file.jsonl>` also writes what the bot sent, for `capdiff` against a vanilla capture.

use std::time::Duration;

use acacia_bot::client::{Client, TransportKind};
use acacia_bot::proto::packets::{
    ClientCacheBlobStatus, ClientCacheStatus, ClientCameraAimAssist, ClientMovementPredictionSync, ClientToServerHandshake, EmoteList, PlayerAction, PlayerAuthInput,
    RequestChunkRadius, ResourcePackClientResponse, ServerboundLoadingScreen, SetLocalPlayerAsInitialized, SubchunkRequest,
};
use acacia_bot::proto::types::Action;
use acacia_bot::proto::Packet;
use acacia_bot::{Bot, BotConfig};
use acacia_testserver::{FakeServer, Received, Script};

fn first(got: &[Received], id: u32) -> &Received {
    got.iter().find(|r| r.packet.id == id).unwrap_or_else(|| panic!("bot never sent packet {id}"))
}

fn ms(r: &Received) -> u128 {
    r.t.as_millis()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn idle_bot_follows_the_vanilla_join_timeline() {
    let server = FakeServer::start(Script::bds_spawn()).await.unwrap();
    let builder = Client::builder(server.addr().to_string()).offline("FakeTester").transport(TransportKind::RakNet);
    let mut bot = Bot::connect(builder, BotConfig::default()).await.expect("bot joins the fake server");
    // Long enough for ClientMovementPredictionSync, ~9.9 s after the spawn PlayerAction, with room for a loaded
    // test box (14 s missed it once while four BDS and their builds ran; alone it passes every time).
    let _ = tokio::time::timeout(Duration::from_secs(24), async { while bot.next().await.is_some() {} }).await;
    if let Some(path) = std::env::var_os("FAKE_CAPTURE") {
        server.write_capture(path.as_ref()).unwrap();
    }
    let got = server.received();
    let spawn = server.spawned_after_login().expect("server reached PlayerSpawn").as_millis();

    // Login replies after vanilla's reaction times (session/deferred.rs).
    let handshake = ms(first(&got, ClientToServerHandshake::ID));
    // Vanilla waits 30-120 ms; the floor is what's checked (never at once), the ceiling only roughly: a loaded test
    // box delayed it to 621 ms once.
    assert!((30..=1000).contains(&handshake), "handshake reply after {handshake} ms");
    let cache = first(&got, ClientCacheStatus::ID);
    assert!(cache.packet.decode::<ClientCacheStatus>().unwrap().enabled, "blob cache reported on");
    let packs: Vec<&Received> = got.iter().filter(|r| r.packet.id == ResourcePackClientResponse::ID).collect();
    assert_eq!(packs.len(), 2);
    // By arrival order, not time: a late flush under load sends both in one batch, with the same millisecond.
    let at = |id: u32| got.iter().position(|r| r.packet.id == id).expect("sent");
    assert!(at(ClientCacheStatus::ID) < at(ResourcePackClientResponse::ID), "cache status before the first pack reply, as vanilla");
    first(&got, RequestChunkRadius::ID);

    // Nothing about blobs before spawn; the first status ~400 ms after it.
    let status = ms(first(&got, ClientCacheBlobStatus::ID));
    assert!(status >= spawn + 300, "first blob status {status} ms, spawn {spawn} ms");

    // The loading-screen sequence (spawn.rs): screen start/end around the first inputs, then initialised.
    let screens: Vec<u128> = got.iter().filter(|r| r.packet.id == ServerboundLoadingScreen::ID).map(ms).collect();
    assert_eq!(screens.len(), 2);
    let inputs: Vec<u128> = got.iter().filter(|r| r.packet.id == PlayerAuthInput::ID).map(ms).collect();
    assert!(inputs[0] < screens[1], "inputs start on the loading screen");
    assert!(ms(first(&got, SetLocalPlayerAsInitialized::ID)) >= screens[1]);

    // ~20 inputs a second.
    let mut gaps: Vec<u128> = inputs.windows(2).map(|w| w[1] - w[0]).collect();
    gaps.sort_unstable();
    let median = gaps[gaps.len() / 2];
    assert!((35..=65).contains(&median), "median input gap {median} ms");

    // Sub-chunks requested; no PlayerAction(Respawn) at spawn (docs/research/vanilla-actions-2026-10-02.md,
    // "Join / spawn"); prediction sync ~9.9 s after the bot settles (its cleared aim assist).
    first(&got, SubchunkRequest::ID);
    assert!(!got.iter().any(|r| r.packet.decode::<PlayerAction>().is_ok_and(|a| a.action == Action::Respawn)));
    let sync = ms(first(&got, ClientMovementPredictionSync::ID)) - ms(first(&got, ClientCameraAimAssist::ID));
    assert!((9_400..=10_600).contains(&sync), "prediction sync {sync} ms after settling");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn physics_bot_follows_the_vanilla_loading_screen() {
    let server = FakeServer::start(Script::bds_spawn()).await.unwrap();
    let builder = Client::builder(server.addr().to_string()).offline("PhysicsTester").transport(TransportKind::RakNet);
    let mut bot = Bot::connect(builder, BotConfig { physics: true, ..BotConfig::default() }).await.expect("bot joins the fake server");
    let _ = tokio::time::timeout(Duration::from_secs(8), async { while bot.next().await.is_some() {} }).await;
    assert!(bot.bedrock().and_then(|b| b.movement()).is_some_and(|m| m.is_started()), "the simulation took over");

    let got = server.received();
    let order = [ServerboundLoadingScreen::ID, EmoteList::ID, PlayerAuthInput::ID, SetLocalPlayerAsInitialized::ID, ClientCameraAimAssist::ID];
    let at = order.map(|id| got.iter().position(|r| r.packet.id == id).unwrap_or_else(|| panic!("bot never sent packet {id}")));
    assert!(at.is_sorted(), "spawn packets out of order: {at:?}");
    let screens: Vec<u128> = got.iter().filter(|r| r.packet.id == ServerboundLoadingScreen::ID).map(ms).collect();
    assert_eq!(screens.len(), 2);
    assert!(screens[1] - screens[0] >= 1800, "loading screen lasted {} ms", screens[1] - screens[0]);

    let ticks: Vec<u64> = got.iter().filter_map(|r| r.packet.decode::<PlayerAuthInput>().ok()).map(|i| i.tick).collect();
    assert!(ticks.windows(2).all(|w| w[1] == w[0] + 1), "input ticks run on into the simulation: {ticks:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn breaking_right_after_the_join_waits_for_the_loading_screen() {
    let server = FakeServer::start(Script::bds_spawn()).await.unwrap();
    let builder = Client::builder(server.addr().to_string()).offline("FakeDigger").transport(TransportKind::RakNet);
    let mut bot = Bot::connect(builder, BotConfig { physics: true, ..BotConfig::default() }).await.expect("bot joins the fake server");
    let feet = &bot.state().player.position;
    let air = [feet.x.floor() as i32, feet.y.floor() as i32 + 1, feet.z.floor() as i32];
    let refused = bot.break_block(air).await.unwrap_err().to_string();
    assert!(refused.contains("nothing to break"), "{refused}");
    assert!(server.received().iter().any(|r| r.packet.id == SetLocalPlayerAsInitialized::ID), "left the loading screen first");
}
