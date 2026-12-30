//! Building a championship: the itinerary drawn from the stage pool by the config, the clocks, conditions and
//! services, and the field seated in the roster's teams and cars.

use rbr_lang::t;

use super::*;
use crate::config::Surface;

/// The mid-leg service (minutes).
const SERVICE_MID: u32 = 20;

/// The overnight service between a rally's legs (minutes).
pub(super) const SERVICE_NIGHT: u32 = 45;

/// The team a roster without teams gets.
fn default_team() -> Team {
    Team {
        name: "Works team".into(),
        budget: 4,
        manager_style: 3,
        mechanics: 6,
        engineering: 3,
        specialities: vec![],
        difficulties: vec![],
        history: 0,
        nationality: 0,
        manager: String::new(),
    }
}

/// A rally's name from its stages: the first stage's name without a trailing variant (`II`, `2`, `B`) and `Rally`.
pub fn rally_name(stages: &[StageRef]) -> String {
    let base = stages.first().map(|s| s.name.as_str()).unwrap_or(t!("season.rally"));
    let words: Vec<&str> = base.split_whitespace().collect();
    let mut end = words.len();
    if end > 1 {
        let last = words[end - 1];
        let variant = last.len() == 1
            || last.parse::<u32>().is_ok()
            || matches!(last, "I" | "II" | "III" | "IV" | "V" | "VI" | "VII" | "VIII");
        if variant {
            end -= 1;
        }
    }
    t!("season.rally_name", place = words[..end.max(1)].join(" "))
}

fn pool_stages<'a>(config: &EventConfig, stages: &'a [StageRef]) -> Vec<&'a StageRef> {
    stages
        .iter()
        .filter(|s| match config.pool {
            StagePool::Retail => !s.community,
            StagePool::Community => s.community,
            StagePool::All => true,
        })
        .collect()
}

impl Event {
    /// Builds the event from the seed's plan of `stages` ([`Event::plan`]), then as [`Event::build_planned`].
    pub fn build(
        config: EventConfig,
        stages: &[StageRef],
        class_cars: &[String],
        roster: &Roster,
        profile: &dyn Fn(&StageRef) -> StageProfile,
    ) -> Result<Event, String> {
        let plan = Event::plan(&config, stages)?;
        Event::build_planned(config, &plan, class_cars, roster, profile)
    }

    /// Sets each entrant's car factor on every stage: `factor(stage, car)` for the entrant's car model (a catalog key),
    /// its time on the stage over the track's.
    pub fn set_car_factors(&mut self, factor: &dyn Fn(&StageRef, &str) -> f32) {
        for stage in self.rallies.iter_mut().flat_map(|r| r.stages.iter_mut()) {
            stage.car_factors = self.field.iter().map(|e| factor(&stage.stage, &e.car)).collect();
        }
    }

    /// The seed's plan of the event from `stages` (the installed pool) by the config's length, pool and surfaces.
    pub fn plan(config: &EventConfig, stages: &[StageRef]) -> Result<Vec<RallyPlan>, String> {
        let Length { rallies, legs, stages: count } = config.length;
        if rallies == 0 || count == 0 {
            return Err(t!("season.no_stages").to_owned());
        }
        if legs == 0 || legs > count {
            return Err(t!("season.short_legs").to_owned());
        }
        let pool = pool_stages(config, stages);
        if pool.is_empty() {
            return Err(t!("season.empty_pool").to_owned());
        }
        let mut rng = CrtRand::srand(config.seed);
        let rally_surface = match config.surfaces {
            Surfaces::Only(s) if pool.iter().any(|p| p.surface == s) => vec![s; rallies as usize],
            Surfaces::Only(Surface::Gravel) => return Err(t!("season.no_gravel_stages").to_owned()),
            Surfaces::Only(Surface::Tarmac) => return Err(t!("season.no_tarmac_stages").to_owned()),
            Surfaces::Only(Surface::Snow) => return Err(t!("season.no_snow_stages").to_owned()),
            Surfaces::Mixed => calendar(&pool, rallies as usize, &mut rng),
        };
        let sizes = leg_sizes(count as usize, legs as usize);
        let mut visited: Vec<&str> = Vec::new();
        let mut plan = Vec::new();
        for &surface in &rally_surface {
            let picked = pick_stages(&pool, surface, &sizes, &mut visited, &mut rng);
            let mut rest = picked.into_iter();
            let legs: Vec<Vec<StageRef>> = sizes.iter().map(|&n| rest.by_ref().take(n).collect()).collect();
            plan.push(RallyPlan { name: rally_name(&legs[0]), legs });
        }
        Ok(plan)
    }

    /// Builds the event from `plan`: each rally's clocks, conditions and services by the config's daylight and weather,
    /// and the field from `class_cars` (catalog keys of the config's class), seated in `roster`'s teams and cars. The
    /// config's length becomes the plan's (its rallies, most legs and most stages). `profile` gives a stage's profile
    /// for the class (`track::profile` over its driveline, or `StageProfile::flat` without one): its reference times
    /// and the AI track the engine drives.
    pub fn build_planned(
        mut config: EventConfig,
        plan: &[RallyPlan],
        class_cars: &[String],
        roster: &Roster,
        profile: &dyn Fn(&StageRef) -> StageProfile,
    ) -> Result<Event, String> {
        if plan.is_empty() || plan.iter().any(|r| r.legs.is_empty() || r.legs.iter().any(Vec::is_empty)) {
            return Err(t!("season.empty_leg").to_owned());
        }
        let most = |f: &dyn Fn(&RallyPlan) -> usize| plan.iter().map(f).max().unwrap_or(0).min(255) as u8;
        config.length = Length {
            rallies: plan.len().min(255) as u8,
            legs: most(&|r| r.legs.len()),
            stages: most(&|r| r.legs.iter().map(Vec::len).sum()),
        };
        // The conditions draw apart from the plan's, so an edited plan keeps the seed's weather.
        let mut rng = CrtRand::srand(config.seed ^ 0x3EA7);
        let built: Vec<Rally> = plan.iter().map(|r| draw_rally(&config, r, &mut rng, profile)).collect();
        let (field, contenders) =
            field::field(class_cars, config.field_size as usize, config.difficulty, config.seed ^ 0xF1E1D, roster);
        let teams = if roster.teams.is_empty() { vec![default_team()] } else { roster.teams.clone() };
        let costs = teams.iter().map(TeamCosts::new).collect();
        let results = built.iter().map(|r| vec![(None, Vec::new()); r.stages.len()]).collect();
        let penalties = built.iter().map(|_| vec![0.0; field.len()]).collect();
        let news = built.iter().map(|_| Vec::new()).collect();
        let pace = pace_for(config.difficulty);
        Ok(Event {
            config,
            rallies: built,
            field,
            contenders,
            teams,
            costs,
            pace,
            results,
            penalties,
            news,
            turn: Turn::Welcome { rally: 0 },
            physics: ngp_physics(),
        })
    }
}

/// Shuffles `items` with the seed.
fn shuffle<T>(items: &mut [T], rng: &mut CrtRand) {
    for i in (1..items.len()).rev() {
        let j = (rng.draw() as usize) % (i + 1);
        items.swap(i, j);
    }
}

/// The locations (stage families) on `surface`, each with its stages, in the pool's order.
fn locations<'a>(pool: &[&'a StageRef], surface: Surface) -> Vec<(&'a str, Vec<&'a StageRef>)> {
    let mut found: Vec<(&str, Vec<&StageRef>)> = Vec::new();
    for s in pool.iter().copied().filter(|s| s.surface == surface) {
        match found.iter_mut().find(|(k, _)| *k == s.family) {
            Some((_, stages)) => stages.push(s),
            None => found.push((s.family.as_str(), vec![s])),
        }
    }
    found
}

/// A season's surfaces on mixed: as a calendar, every surface of the pool once where the rallies allow, the rest
/// drawn by how many locations each surface has (gravel mostly, as the WRC's), in a shuffled order.
fn calendar(pool: &[&StageRef], rallies: usize, rng: &mut CrtRand) -> Vec<Surface> {
    let mut surfaces: Vec<Surface> = pool.iter().map(|s| s.surface).collect();
    surfaces.sort_by_key(|s| *s as u8);
    surfaces.dedup();
    shuffle(&mut surfaces, rng);
    let weights: Vec<usize> = surfaces.iter().map(|&s| locations(pool, s).len()).collect();
    let mut rounds: Vec<Surface> = surfaces.iter().copied().take(rallies).collect();
    while rounds.len() < rallies {
        let (mut at, mut k) = ((rng.draw() as usize) % weights.iter().sum::<usize>(), 0);
        while at >= weights[k] {
            at -= weights[k];
            k += 1;
        }
        rounds.push(surfaces[k]);
    }
    shuffle(&mut rounds, rng);
    rounds
}

/// One rally's stages on `surface` for legs of `sizes`. The rally keeps to one location, as real rallies do: one not
/// yet `visited` this season where the pool allows, with stages enough for a loop each leg where one has. Each leg
/// is a loop of new stages run twice, the midday service between the passes (the second pass a stage short on an
/// odd leg); the rest of the surface fills a location too small, and a pool too small runs stages again.
fn pick_stages<'a>(
    pool: &[&'a StageRef],
    surface: Surface,
    sizes: &[usize],
    visited: &mut Vec<&'a str>,
    rng: &mut CrtRand,
) -> Vec<StageRef> {
    let loops: Vec<usize> = sizes.iter().map(|n| n.div_ceil(2)).collect();
    let need: usize = loops.iter().sum();
    let mut places = locations(pool, surface);
    // The best places: unvisited first, then those with stages for every loop; the seed draws among them.
    let rank = |(family, stages): &(&str, Vec<&StageRef>)| (visited.contains(family), stages.len() < need);
    let best = places.iter().map(rank).min().expect("the surface has stages");
    places.retain(|p| rank(p) == best);
    let (home, mut order) = places.swap_remove((rng.draw() as usize) % places.len());
    visited.push(home);
    shuffle(&mut order, rng);
    let mut rest: Vec<&StageRef> = pool.iter().copied().filter(|s| s.surface == surface && s.family != home).collect();
    shuffle(&mut rest, rng);
    order.extend(rest);
    let mut next = order.iter().cycle();
    let mut picked = Vec::new();
    for (&size, &first) in sizes.iter().zip(&loops) {
        let pass: Vec<&StageRef> = next.by_ref().take(first).copied().collect();
        picked.extend(pass.iter().chain(&pass).take(size).map(|s| (*s).clone()));
    }
    picked
}

/// The stages of each of `legs` legs over `stages`, the earlier legs the longer.
fn leg_sizes(stages: usize, legs: usize) -> Vec<usize> {
    (0..legs).map(|leg| stages / legs + usize::from(leg < stages % legs)).collect()
}

/// Draws one rally's itinerary: each leg a day, its start clocks from 08:00 (21:00 at night) with service gaps; the
/// conditions by the weather (changeable per leg); on realistic daylight the first day's last stages at dusk or night.
fn draw_rally(
    config: &EventConfig,
    plan: &RallyPlan,
    rng: &mut CrtRand,
    profile: &dyn Fn(&StageRef) -> StageProfile,
) -> Rally {
    // Changeable weather is drawn per leg.
    let mut leg_conditions = Vec::new();
    for _ in &plan.legs {
        leg_conditions.push(match config.weather {
            Weather::Dry => Conditions::Dry,
            Weather::Wet => Conditions::Wet,
            Weather::Changeable => {
                let r = (rng.draw() as usize) % 10;
                if r < 5 {
                    Conditions::Dry
                } else if r < 8 {
                    Conditions::Damp
                } else {
                    Conditions::Wet
                }
            }
        });
    }
    let morning: f32 = match config.daylight {
        Daylight::Night => 21.0,
        _ => 8.0,
    };
    let mut stages = Vec::new();
    for (leg, run) in plan.legs.iter().enumerate() {
        let size = run.len();
        // A leg is a day: it starts the next morning (evening at night).
        let mut clock = morning;
        let dusk_from = size.saturating_sub(2);
        for (pos, stage) in run.iter().enumerate() {
            let conditions = leg_conditions[leg];
            let wet = conditions.wetness();
            let profile = profile(stage);
            let reference = profile.reference(wet);
            if matches!(config.daylight, Daylight::Realistic) && leg == 0 && pos >= dusk_from && size > 1 {
                clock = clock.max(19.0 + 0.5 * (pos - dusk_from) as f32);
            }
            let at = clock % 24.0;
            // The next stage follows the reference time and a gap, longer after a wet stage.
            clock += reference / 3600.0 + 0.45 + 0.15 * wet;
            // Services: about 20 minutes mid-leg, 45 overnight at the end of a leg but the last.
            let last_leg = leg + 1 == plan.legs.len();
            let service_after = if pos + 1 == size && !last_leg {
                Some(SERVICE_NIGHT)
            } else if pos + 1 == size.div_ceil(2) && !(last_leg && pos + 1 == size) {
                Some(SERVICE_MID)
            } else {
                None
            };
            if let Some(m) = service_after {
                clock += m as f32 / 60.0;
            }
            stages.push(ItineraryStage {
                stage: stage.clone(),
                clock: at,
                conditions,
                reference: profile.dry,
                track: profile.track(0, PAR_SCALE),
                service_after,
                car_factors: Vec::new(),
            });
        }
    }
    Rally { name: plan.name.clone(), stages }
}
