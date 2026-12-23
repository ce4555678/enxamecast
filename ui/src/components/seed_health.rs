use enxame_shared::{SeedHealth as Level, StreamStats};
use leptos::prelude::*;

use crate::state::use_store;

/// How many seeds are connected and what that says about the torrent's health.
#[component]
pub fn SeedHealth(stats: RwSignal<StreamStats>) -> impl IntoView {
    let store = use_store();
    let class = move || match stats.get().seed_health() {
        Level::Unknown | Level::Idle => "seed-health",
        Level::NoSeeds => "seed-health none",
        Level::Weak => "seed-health weak",
        Level::Fair => "seed-health fair",
        Level::Good => "seed-health good",
    };
    let label = move || {
        let t = store.t();
        let s = stats.get();
        match s.seed_health() {
            Level::Unknown => t.health_unknown.to_string(),
            Level::Idle => t.health_idle.to_string(),
            Level::NoSeeds => t.health_none.to_string(),
            Level::Weak => format!("{} · {}", s.seeds, t.health_weak),
            Level::Fair => format!("{} · {}", s.seeds, t.health_fair),
            Level::Good => format!("{} · {}", s.seeds, t.health_good),
        }
    };
    view! { <span class=class title=move || store.t().health_title>{label}</span> }
}
