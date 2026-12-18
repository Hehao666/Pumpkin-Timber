use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
};

use pumpkin_plugin_api::{
    Context, EventHandler, EventPriority, EventRef, Player, Plugin, PluginMetadata, Result, Server,
    World,
    common::{BlockPos, GameMode},
    events::BlockBreakEvent,
    register_plugin, scheduler,
    uuid::Uuid,
    world::{BlockFlags, BlockState, get_block_ids_in_tag},
};

use crate::tree::{self, Block, Link, Pos, WideTree};

struct PumpkinTimber;

impl Plugin for PumpkinTimber {
    fn new() -> Self {
        Self
    }

    fn metadata(&self) -> PluginMetadata {
        PluginMetadata {
            name: "Pumpkin Timber".into(),
            version: env!("CARGO_PKG_VERSION").into(),
            authors: Vec::new(),
            description: "Fell trees by chopping the bottom log.".into(),
            dependencies: Vec::new(),
            permissions: Vec::new(),
        }
    }

    async fn on_load(&self, context: Context) -> Result<()> {
        context.register_event_handler::<BlockBreakEvent, _>(Felling, EventPriority::Normal, false);
        Ok(())
    }
}

struct Felling;

impl EventHandler<BlockBreakEvent> for Felling {
    async fn handle(&self, _: Server, event: EventRef<'_, BlockBreakEvent>) {
        let Ok(event) = event.get() else { return };
        if event.cancelled || !event.should_drop {
            return;
        }
        let Some(player) = event.player else { return };
        if !can_fell(&player) {
            return;
        }
        let Some(leaves) = leaf_types(&event.block) else {
            return;
        };
        let base_state = event.target_world.get_block_state(event.block_pos);
        if !has_property(&base_state, "axis", "y") {
            return;
        }
        let Some(ticket) = Ticket::take(player.get_id()) else {
            return;
        };
        let slot = player.get_selected_slot();
        let Some(stack) = player.get_inventory().get_main_hand() else {
            return;
        };
        if !stack.has_tag("minecraft:axes".into()).await {
            return;
        }
        let job = Fell {
            world: event.target_world.get_uuid(),
            base: into_pos(event.block_pos),
            trunk: base_state.block_name,
            leaves,
            slot,
            axe: stack.get_registry_key().await,
        };
        // A break event is dispatched before Pumpkin removes the original block.
        scheduler::schedule_delayed_task(1, |server| async move {
            job.run(server, ticket).await;
        });
    }
}

struct Fell {
    world: Uuid,
    base: Pos,
    trunk: String,
    leaves: &'static [&'static str],
    slot: u8,
    axe: String,
}

impl Fell {
    async fn run(self, server: Server, ticket: Ticket) {
        let Some(player) = server.get_player_by_uuid(ticket.0) else {
            return;
        };
        let world = player.get_world();
        if !same_id(world.get_uuid(), self.world)
            || !near(&player, self.base)
            || !loaded(&world, self.base)
        {
            return;
        }
        if !world.get_block_state(into_block_pos(self.base)).is_air {
            return;
        }

        let mut types = HashMap::new();
        let Some(plan) = tree::scan(self.base, wide_species(&self.trunk), |pos| {
            if !loaded(&world, pos) {
                return None;
            }
            let pos = into_block_pos(pos);
            let id = world.get_block_state_id(pos);
            Some(
                *types
                    .entry(id)
                    .or_insert_with(|| self.classify(world.get_block_state(pos))),
            )
        }) else {
            return;
        };

        let leaves = tree::canopy(plan.logs.iter().map(|(pos, _)| *pos), |pos| {
            if !loaded(&world, pos) {
                return None;
            }
            let state = world.get_block_state(into_block_pos(pos));
            self.is_natural_leaf(&state).then_some(state.block_id)
        });
        Cut {
            job: self,
            ticket,
            logs: plan.logs.into(),
            leaves,
            batch: if plan.wide { 16 } else { usize::MAX },
        }
        .run(server)
        .await;
    }

    fn is_natural_leaf(&self, state: &BlockState) -> bool {
        self.leaves.contains(&vanilla_name(&state.block_name))
            && has_property(state, "persistent", "false")
    }

    fn classify(&self, state: BlockState) -> Block {
        if state.block_name == self.trunk {
            return if has_property(&state, "axis", "y") {
                Block::Upright(state.id)
            } else {
                Block::Trunk(state.id)
            };
        }
        let name = vanilla_name(&state.block_name);
        if self.is_natural_leaf(&state) {
            return Block::Leaves;
        }
        if matches!(
            name,
            "grass_block"
                | "dirt"
                | "coarse_dirt"
                | "rooted_dirt"
                | "podzol"
                | "mycelium"
                | "moss_block"
                | "pale_moss_block"
                | "mud"
                | "muddy_mangrove_roots"
                | "mangrove_roots"
        ) {
            return Block::Soil;
        }
        Block::Other
    }
}

struct Cut {
    job: Fell,
    ticket: Ticket,
    logs: VecDeque<(Pos, u16)>,
    leaves: VecDeque<(Pos, u16)>,
    batch: usize,
}

impl Cut {
    async fn run(mut self, server: Server) {
        let Some(player) = server.get_player_by_uuid(self.ticket.0) else {
            return;
        };
        let world = player.get_world();
        if !same_id(world.get_uuid(), self.job.world)
            || !loaded(&world, self.job.base)
            || !world.get_block_state(into_block_pos(self.job.base)).is_air
        {
            return;
        }
        for _ in 0..self.batch {
            let Some((pos, state)) = self.logs.pop_front() else {
                break;
            };
            let Some(player) = server.get_player_by_uuid(self.ticket.0) else {
                return;
            };
            if !can_fell(&player) || player.get_selected_slot() != self.job.slot {
                return;
            }
            let Some(axe) = player.get_inventory().get_main_hand() else {
                return;
            };
            if axe.get_registry_key().await != self.job.axe
                || player.get_selected_slot() != self.job.slot
                || !same_id(player.get_world().get_uuid(), self.job.world)
                || !near(&player, self.job.base)
                || !can_fell(&player)
                || !loaded(&world, pos)
            {
                return;
            }
            let pos = into_block_pos(pos);
            if world.get_block_state_id(pos) != state || !player.break_block(pos).await {
                return;
            }
        }
        if !self.logs.is_empty() {
            scheduler::schedule_delayed_task(1, move |server| Box::pin(self.run(server)));
        } else if !self.leaves.is_empty() {
            let name = world.get_id();
            let id = self.job.world;
            // Let the server propagate vanilla leaf distances before checking support again.
            scheduler::schedule_delayed_task(12, move |server| {
                decay(server, name, id, self.leaves)
            });
        }
    }
}

async fn decay(server: Server, name: String, id: Uuid, mut leaves: VecDeque<(Pos, u16)>) {
    let Some(world) = server.get_world_by_name(&name) else {
        return;
    };
    if !same_id(world.get_uuid(), id) {
        return;
    }
    let supports = get_block_ids_in_tag("minecraft:prevents_nearby_leaf_decay");
    let leaf_types = get_block_ids_in_tag("minecraft:leaves");
    if supports.is_empty() || leaf_types.is_empty() {
        return;
    }

    for _ in 0..16 {
        let Some((pos, block_id)) = leaves.pop_front() else {
            return;
        };
        if !loaded(&world, pos) {
            continue;
        }
        let state = world.get_block_state(into_block_pos(pos));
        if state.block_id != block_id
            || !has_property(&state, "persistent", "false")
            || !has_property(&state, "distance", "7")
            || tree::may_have_support(pos, |near| {
                if !loaded(&world, near) {
                    return None;
                }
                let id = world.get_block_id(into_block_pos(near));
                Some(if supports.contains(&id) {
                    Link::Support
                } else if leaf_types.contains(&id) {
                    Link::Leaf
                } else {
                    Link::Other
                })
            })
        {
            continue;
        }
        let flags = BlockFlags::NOTIFY_NEIGHBORS | BlockFlags::NOTIFY_LISTENERS;
        let _ = world.break_block(into_block_pos(pos), true, flags).await;
    }

    if !leaves.is_empty() {
        scheduler::schedule_delayed_task(1, move |server| {
            Box::pin(decay(server, name, id, leaves))
        });
    }
}

static ACTIVE: Mutex<Vec<Uuid>> = Mutex::new(Vec::new());

struct Ticket(Uuid);

impl Ticket {
    fn take(id: Uuid) -> Option<Self> {
        let mut active = ACTIVE.lock().ok()?;
        if active.len() >= 8 || active.iter().any(|other| same_id(*other, id)) {
            return None;
        }
        active.push(id);
        Some(Self(id))
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        if let Ok(mut active) = ACTIVE.lock() {
            active.retain(|id| !same_id(*id, self.0));
        }
    }
}

fn same_id(a: Uuid, b: Uuid) -> bool {
    a.high == b.high && a.low == b.low
}

fn can_fell(player: &Player) -> bool {
    player.get_gamemode() == GameMode::Survival
        && !player.is_sneaking()
        && player.get_health() > 0.0
}

fn near(player: &Player, Pos(x, y, z): Pos) -> bool {
    let (px, py, pz) = player.get_position();
    (px - (f64::from(x) + 0.5)).powi(2)
        + (py - f64::from(y)).powi(2)
        + (pz - (f64::from(z) + 0.5)).powi(2)
        <= 64.0
}

fn loaded(world: &World, Pos(x, _, z): Pos) -> bool {
    world.is_chunk_loaded(x.div_euclid(16), z.div_euclid(16))
}

fn has_property(state: &BlockState, key: &str, value: &str) -> bool {
    state.properties.iter().any(|(k, v)| k == key && v == value)
}

fn vanilla_name(name: &str) -> &str {
    name.strip_prefix("minecraft:").unwrap_or(name)
}

fn wide_species(log: &str) -> Option<WideTree> {
    match vanilla_name(log) {
        "dark_oak_log" | "pale_oak_log" => Some(WideTree::Oak),
        "spruce_log" => Some(WideTree::Spruce),
        "jungle_log" => Some(WideTree::Jungle),
        _ => None,
    }
}

fn leaf_types(trunk: &str) -> Option<&'static [&'static str]> {
    Some(match vanilla_name(trunk) {
        "oak_log" => &["oak_leaves", "azalea_leaves", "flowering_azalea_leaves"],
        "spruce_log" => &["spruce_leaves"],
        "birch_log" => &["birch_leaves"],
        "jungle_log" => &["jungle_leaves"],
        "acacia_log" => &["acacia_leaves"],
        "dark_oak_log" => &["dark_oak_leaves"],
        "mangrove_log" => &["mangrove_leaves"],
        "cherry_log" => &["cherry_leaves"],
        "poplar_log" => &[
            "red_poplar_leaves",
            "orange_poplar_leaves",
            "yellow_poplar_leaves",
        ],
        "pale_oak_log" => &["pale_oak_leaves"],
        _ => return None,
    })
}

fn into_pos(pos: BlockPos) -> Pos {
    Pos(pos.x, pos.y, pos.z)
}

fn into_block_pos(Pos(x, y, z): Pos) -> BlockPos {
    BlockPos { x, y, z }
}

register_plugin!(PumpkinTimber);
