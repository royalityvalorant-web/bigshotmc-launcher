//! Discord Rich Presence. Discord kapalıysa ya da hata olursa sessizce yeniden dener, launcher'ı etkilemez.

use discord_rich_presence::{
    activity::{Activity, Assets, Timestamps},
    DiscordIpc, DiscordIpcClient,
};
use std::{
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

#[derive(Clone, PartialEq)]
pub enum Presence {
    /// Launcher açık, oyunda değil.
    Idle,
    /// Oyunda; sayı oyunun başlangıç zamanı (unix saniye), Discord geçen süreyi gösterir.
    Playing(i64),
}

struct Inner {
    want: Mutex<(bool, Presence)>, // (açık mı, durum)
}

#[derive(Clone)]
pub struct Rpc(Arc<Inner>);

fn build<'a>(p: &Presence, site: &'a str, text: &'a str) -> Activity<'a> {
    let a = Activity::new().assets(Assets::new().large_image("logo").large_text("BigShotMC"));
    match p {
        Presence::Playing(t) => a.details(site).state(text).timestamps(Timestamps::new().start(*t)),
        Presence::Idle => a.details("BigShotMC Launcher").state("Ana menüde"),
    }
}

impl Rpc {
    /// `app_id` boşsa hiçbir şey yapmaz. `site`: ikinci satır, `text`: üçüncü satır (oyundayken).
    pub fn start(app_id: &'static str, site: &'static str, text: &'static str) -> Rpc {
        let rpc = Rpc(Arc::new(Inner { want: Mutex::new((true, Presence::Idle)) }));
        if app_id.is_empty() {
            return rpc;
        }
        let me = rpc.clone();
        thread::spawn(move || {
            let mut client: Option<DiscordIpcClient> = None;
            let mut sent: Option<Presence> = None;
            loop {
                let (on, pres) = me.0.want.lock().map(|g| g.clone()).unwrap_or((false, Presence::Idle));
                if !on {
                    if let Some(mut c) = client.take() {
                        let _ = c.clear_activity();
                        let _ = c.close();
                    }
                    sent = None;
                } else {
                    if client.is_none() {
                        let mut c = DiscordIpcClient::new(app_id);
                        if c.connect().is_ok() {
                            client = Some(c);
                            sent = None;
                        }
                    }
                    if let Some(c) = client.as_mut() {
                        if sent.as_ref() != Some(&pres) {
                            if c.set_activity(build(&pres, site, text)).is_ok() {
                                sent = Some(pres);
                            } else {
                                client = None; // bağlantı koptu, sonraki turda yeniden bağlan
                                sent = None;
                            }
                        }
                    }
                }
                thread::sleep(Duration::from_secs(3));
            }
        });
        rpc
    }

    pub fn set(&self, p: Presence) {
        if let Ok(mut g) = self.0.want.lock() { g.1 = p; }
    }
    pub fn enable(&self, on: bool) {
        if let Ok(mut g) = self.0.want.lock() { g.0 = on; }
    }
}
