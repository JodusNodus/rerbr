//! The car's step ([`CarPhysics::step`]) as its stages, in the order they run: the ground under the wheels, the hubs'
//! travel on it, the tyres' forces at the new travel with what is read of them, the driveline and the wheels' spins, the
//! loads on the body and the body's motion. Each stage takes what the ones before it found; what lasts is the car's.

use super::*;

/// The car as the step opens, which every stage reads.
struct Opening {
    dt: f32,
    air: Air,
    /// ISO car frame to world.
    r: Mat3,
    /// The body's angular velocity, world, rad/s.
    omega: Vec3,
    /// The rack's travel in this step and in the last one, m.
    rack: f32,
    rack_prev: f32,
    /// The wheels' travels before the hubs move, m.
    travels: [f32; 4],
}

/// A tyre's force in this step with the ground directions it acts along, world; all 0 for a wheel in the air.
#[derive(Clone, Copy, Default)]
struct Contact {
    tyre: TyreForce,
    forward: Vec3,
    left: Vec3,
}

impl Contact {
    /// The tyre's in-plane force on the car, N.
    fn tangential(&self) -> Vec3 {
        self.forward * self.tyre.forward + self.left * self.tyre.left
    }
}

impl Car {
    /// One step of `dt` s, a positive finite time.
    pub(super) fn advance(&mut self, dt: f32, control: &CarControl, world: &mut dyn WorldQuery) {
        // A cut tyre's air goes on leaking through the step.
        for tyre in &mut self.tyres {
            tyre.tick(dt);
        }
        // Steering: the rack follows the control directly (no slew); the corners' kinematics turn the wheels by it.
        // Positive control steers right.
        let rack_prev = self.rack;
        self.rack = control.steering.clamp(-1.0, 1.0) * self.rack_full;
        let r = self.rotation();
        let open = Opening {
            dt,
            air: self.air(),
            r,
            omega: r * self.ang_vel,
            rack: self.rack,
            rack_prev,
            travels: std::array::from_fn(|i| self.wheels[i].travel),
        };

        // As with traction in the hub solve, use the last step's forces. The tyre carries
        // history and must be stepped exactly once even when the mount moves.
        for (pair, model) in self.corners.chunks_exact_mut(2).zip(&mut self.bushings) {
            if let Some(model) = model {
                model.advance(dt, pair, &mut self.resets.hubs);
            }
        }

        // The ground under each hub (one plane for the step), a hub with no state yet put under it, then the hubs'
        // travel stepped with the tyres' vertical forces, and the corners read at the new travel.
        let mut obstacles = std::mem::take(&mut self.obstacles);
        let (hits, planes) = self.find_ground(&open, &mut obstacles, world);
        if self.hub_fresh {
            self.hub_fresh = false;
            self.place_hubs(&open.r, open.rack, &hits);
        }
        let hubs = self.advance_hubs(dt, &open.r, open.rack, &planes, &obstacles);
        obstacles.clear();
        self.obstacles = obstacles;
        let probes = self.probe_corners(&open, &hits, &planes, &hubs);

        // Driveline and wheel spins are solved on this step's tyre forces (at the contacts' state), so the wheels'
        // angular-momentum reaction enters this step's body torque and takes the same semi-implicit drift (the lagged
        // mean-velocity position update) as every other torque, instead of landing a step late.
        let contacts = self.contact_tyres(&open, &probes, &hubs, world);
        let spin_torque = self.turn_wheels(&open, control, &probes, &hubs, &contacts);
        let (force, torque) = self.body_loads(&open, &probes, &hubs, &contacts);
        self.move_body(&open, force, torque, spin_torque);
    }

    /// The ground under each hub, about the sprung centre: the ray's hit and the plane the wheel stands on, both on the
    /// surface's bumps (what is read of the ground, [`Car::ground_reads`], is the mesh's). `obstacles` come to the sprung
    /// centre too, less the slopes a wheel stands on, which are its plane.
    fn find_ground(
        &mut self,
        open: &Opening,
        obstacles: &mut Vec<(usize, WheelObstacle)>,
        world: &mut dyn WorldQuery,
    ) -> ([Option<GroundHit>; 4], [Option<Plane>; 4]) {
        let mut hits: [Option<GroundHit>; 4] = std::array::from_fn(|i| {
            let arg = self.kin_arg(i, open.rack, |j| open.travels[j]);
            suspension::cast(&self.corners[i], &open.r, self.pos_cg, self.cg_iso, arg, world, self.corners[i].radius)
        });
        for (_, o) in obstacles.iter_mut() {
            *o = obstacle::about(*o, self.pos_cg);
        }
        // The tread's own place on the ground under the hub, where that is not one plane.
        let edges: [Option<Plane>; 4] = std::array::from_fn(|i| {
            obstacles.iter().find_map(|&(w, o)| match o {
                WheelObstacle::Ground { at, normal, under: true, .. } if w == i => {
                    Some(Plane { point: Vec3::from_array(at), normal: Vec3::from_array(normal) })
                }
                _ => None,
            })
        });
        obstacles.retain(|(_, o)| !matches!(o, WheelObstacle::Ground { under: true, .. }));
        // Keep the ground report in stage coordinates. For the entire suspension solve
        // use world axes with the opening sprung centre as origin. This keeps small
        // changes of penetration and moment arms independent of distance down the stage.
        let planes = std::array::from_fn(|i| {
            let Some(hit) = &mut hits[i] else {
                self.wheels[i].ground = [0.0; 6];
                return None;
            };
            let ahead = open.r * self.wheels[i].axle.unwrap_or(Vec3::Y).cross(Vec3::Z);
            let forward = ahead.truncate().normalize_or(Vec2::X);
            let patch = Patch { forward: forward.to_array(), length: PATCH_LENGTH, width: self.corners[i].width };
            let bump = world.bump(hit, &patch);
            let [x, y, z] = hit.point;
            let normal = Vec3::from_array(hit.normal).normalize();
            self.wheels[i].ground = [x, y, z, normal.x, normal.y, normal.z];
            let point = (Vec3::from_array(hit.point).as_dvec3() - self.pos_cg).as_vec3();
            let mut plane = Plane { point, normal };
            if let Some(edge) = edges[i] {
                plane = edge;
            }
            // The tyre stands on the bump's height and leans on its slope.
            plane.point.z += bump.height;
            plane.normal = (plane.normal - Vec3::new(bump.slope[0], bump.slope[1], 0.0)).normalize();
            hit.normal = plane.normal.to_array();
            hit.point = plane.point.to_array();
            Some(plane)
        });
        (hits, planes)
    }

    /// The corners at the hubs' new travel, with the wheels' radius and strut motion there.
    fn probe_corners(
        &mut self,
        open: &Opening,
        hits: &[Option<GroundHit>; 4],
        planes: &[Option<Plane>; 4],
        hubs: &[HubStep; 4],
    ) -> [Probe; 4] {
        let loaded_radius: [f32; 4] = std::array::from_fn(|i| {
            let outer = self.corners[i].radius;
            if planes[i].is_some() && hubs[i].tyre > 0.0 {
                self.tyres[i].loaded_radius(hubs[i].tyre, outer).clamp(outer * 0.5, outer)
            } else {
                outer
            }
        });
        let probes: [Probe; 4] = std::array::from_fn(|i| {
            let arg = self.kin_arg(i, open.rack, |j| self.wheels[j].travel);
            let mut p = suspension::assemble(
                &self.corners[i],
                &open.r,
                Vec3::ZERO,
                self.cg_iso,
                arg,
                self.wheels[i].travel,
                self.wheels[i].rate,
                hits[i],
                planes[i].is_some() && hubs[i].tyre > 0.0,
                loaded_radius[i],
            );
            p.pose.spin_axis = crate::damage::wobbled(p.pose.spin_axis, self.effects.hub[i], self.wheels[i].roll);
            p
        });
        for (i, probe) in probes.iter().enumerate() {
            self.wheels[i].loaded_radius = loaded_radius[i];
            self.wheels[i].on_ground = probe.on_ground;
            let rides = probe.on_ground && self.corners[i].on_bump_stop(self.element_travel(i).0);
            self.wheels[i].sound = WheelSound {
                strut_velocity: -probe.rate,
                bump: if rides { probe.rate.max(0.0) } else { 0.0 },
                ..WheelSound::default()
            };
        }
        probes
    }

    /// Every wheel's tyre on its ground, or rolling on in the air, and what the steering, the damage rules and the
    /// presentation read of it.
    fn contact_tyres(
        &mut self,
        open: &Opening,
        probes: &[Probe; 4],
        hubs: &[HubStep; 4],
        world: &mut dyn WorldQuery,
    ) -> [Contact; 4] {
        std::array::from_fn(|i| {
            let (probe, hub) = (&probes[i], &hubs[i]);
            let w = &mut self.wheels[i];
            w.load = if probe.on_ground { hub.tyre } else { 0.0 };
            w.pinch = hub.pinch;
            w.rim = RimRead::default();
            let contact = if probe.on_ground {
                self.roll_tyre(i, open, probes, hub, world)
            } else {
                self.tyres[i].airborne(open.dt, self.wheels[i].spin, self.corners[i].radius);
                let w = &mut self.wheels[i];
                w.surface = None;
                w.axle = None;
                w.v_forward = 0.0;
                Contact::default()
            };
            let loads = self.damage_loads(i, open, probe, hub, &contact);
            let w = &mut self.wheels[i];
            w.loads = loads;
            w.long_slip = contact.tyre.long_slip;
            w.lat_slip = contact.tyre.lat_slip;
            w.moment_up = contact.tyre.moment_up;
            w.left = contact.tyre.left;
            w.forward = contact.tyre.forward;
            w.traction = if probe.on_ground && hub.tyre > 1.0 { contact.tangential() / hub.tyre } else { Vec3::ZERO };
            if i < 2 {
                self.read_steering(i, open, probe, hub, &contact);
            }
            contact
        })
    }

    /// Wheel `i`'s tyre on the ground: the ground it stands on, how its contact moves over it, and the tyre's force.
    fn roll_tyre(
        &mut self,
        i: usize,
        open: &Opening,
        probes: &[Probe; 4],
        hub: &HubStep,
        world: &mut dyn WorldQuery,
    ) -> Contact {
        let (r, probe) = (&open.r, &probes[i]);
        let hit = probe.hit.expect("on the ground has a hit");
        self.wheels[i].surface = Some(hit.surface_tags[0]);
        // Contact-point velocity: body motion plus the wheel's own along its path.
        let n = probe.normal;
        let arm = probe.centre_world + -n * self.wheels[i].loaded_radius;
        let moves = probe.contact_velocity(r, probes[i ^ 1].rate, self.wheels[i].loaded_radius);
        let mut v_contact = self.vel_cg + open.omega.cross(arm) + moves;
        if let Some(b) = &self.corners[i].bushing {
            let turn = b.wheel_turn(probe.pose.spin_axis);
            v_contact += *r * b.velocity.translation + (*r * turn).cross(-n * self.wheels[i].loaded_radius);
        }
        if hub.rim > 0.0 {
            self.wheels[i].rim = RimRead {
                load: hub.rim.min(hub.tyre),
                point: (self.pos_cg + arm.as_dvec3()).as_vec3().to_array(),
                velocity: v_contact.to_array(),
            };
        }
        let spin_axis = *r * probe.pose.spin_axis;
        let (forward, left) = ground_frame(spin_axis, n, self.corners[i].side);
        let (v_forward, v_left) = (v_contact.dot(forward), v_contact.dot(left));
        self.wheels[i].v_forward = v_forward;
        // The wheel's turn on the ground: the car's and its knuckle's.
        let knuckle = self.wheels[i].axle.map_or(0.0, |was| (*r * was).cross(spin_axis).dot(n) / open.dt);
        self.wheels[i].axle = Some(probe.pose.spin_axis);
        let v_car = r.transpose() * self.vel_cg;
        let water_met = crate::wake::water_met(
            probe.pose.centre - self.cg_iso,
            probes[i ^ 2].pose.centre - self.cg_iso,
            self.corners[i].width,
            v_car.truncate(),
            self.ang_vel.z,
        );
        let tyre = self.tyres[i].contact(&TyreInput {
            dt: open.dt,
            load: hub.tyre,
            v_forward,
            v_left,
            spin: self.wheels[i].spin,
            radius: self.corners[i].radius,
            width: self.corners[i].width,
            camber_sin: tyre_camber_sin(spin_axis, n, self.corners[i].side),
            turn: open.omega.dot(n) + knuckle,
            surface: surface_under(world, &hit, water_met),
        });
        self.resets.tyres += u32::from(tyre.lost);
        let rim_speed = self.wheels[i].spin * self.rolling_radius(i);
        self.wheels[i].sound = WheelSound {
            tags: hit.surface_tags,
            blend: hit.surface_blend.clamp(0.0, 1.0),
            slide: tyre.slide,
            ground_speed: libm::hypotf(v_forward, v_left),
            spin_slip: (self.wheels[i].spin - v_forward / self.rolling_radius(i)).abs(),
            slip_speed: (rim_speed - v_forward).abs(),
            lateral_speed: v_left.abs(),
            ..self.wheels[i].sound
        };
        Contact { tyre, forward, left }
    }

    /// The loads the damage rules read: an obstacle's push on wheel `i`, on the ground or not, and the contact's force on
    /// it about the hub's centre (with the aligning moment), along the wheel's longitudinal axis (up crossed with the axle
    /// out of the car), and the force along the axle.
    fn damage_loads(&self, i: usize, open: &Opening, probe: &Probe, hub: &HubStep, contact: &Contact) -> WheelLoads {
        let axle = open.r * probe.pose.spin_axis;
        let longitudinal = (open.r * Vec3::Z).cross(axle).normalize_or_zero();
        let mut loads = WheelLoads {
            strut: hub.strut,
            mount: hub.mount,
            hub_torque: hub.struck.on_hub.dot(longitudinal),
            axle_pull: -axle.dot(hub.struck.force),
        };
        if probe.on_ground {
            let n = probe.normal;
            let on_wheel = contact.tangential() + n * hub.tyre;
            let moment = (-n * self.wheels[i].loaded_radius).cross(on_wheel) + n * contact.tyre.moment_up;
            loads.hub_torque += moment.dot(longitudinal);
            loads.axle_pull -= axle.dot(on_wheel);
        }
        loads
    }

    /// What turns the column by front wheel `i` ([`Car::steer_parts`]).
    fn read_steering(&mut self, i: usize, open: &Opening, probe: &Probe, hub: &HubStep, contact: &Contact) {
        let r = &open.r;
        // The steering line and what a moment about it turns the column by. A leftward moment opposes rightward rack
        // motion. Rack travel per turn retains the FFB convention of 2π times the torque at the rim.
        let line = *r * probe.pose.steer_axis;
        let gain = -self.rack_per_turn * self.corners[i].kin.steer_gain_at_travel(probe.travel, open.rack);
        // Work relative to the steering line. Adding the world position first loses
        // millimetres of trail and scrub several kilometres from the stage origin.
        let centre = *r * (probe.pose.centre - probe.pose.steer_point);
        // An obstacle's push reaches the knuckle at the hub, on the ground or not; what turns the wheel on its bearing
        // does not.
        let axle = *r * probe.pose.spin_axis;
        let Struck { force, on_hub, .. } = hub.struck;
        let on_knuckle = on_hub - axle * axle.dot(on_hub);
        // A multilink's steering axis can also slide along itself. Its pitch adds work per
        // radian to the moment of each force about the line.
        let slide = |force: Vec3| probe.pose.steer_pitch * line.dot(force);
        let struck = gain * (line.dot((centre + *r * self.wheels[i].give).cross(force) + on_knuckle) + slide(force));
        let w = &mut self.wheels[i];
        if !probe.on_ground {
            w.steer_parts = [0.0, 0.0, 0.0, 0.0, struck];
            return;
        }
        // The ground's force at the patch and its aligning moment, about the steering line: the lateral and
        // longitudinal forces at their trail and scrub levers, the load at the caster/KPI lever.
        const ROLLING_SPEED: f32 = 1.0; // m/s, where the moments are whole: the solver's setting
        let (n, radius, tyre) = (probe.normal, w.loaded_radius, &contact.tyre);
        let patch = steer_patch(centre, axle, n, radius, centre - n * radius);
        let lever = |dir: Vec3| gain * (moment_about_line(line, Vec3::ZERO, patch, dir) + slide(dir));
        let fade = (w.v_forward / ROLLING_SPEED).abs().min(1.0);
        w.steer_parts = [
            fade * gain * line.dot(n) * tyre.moment_up,
            fade * lever(contact.left) * tyre.left,
            fade * (lever(contact.forward) * tyre.forward
                + gain
                    * (moment_about_line(line, Vec3::ZERO, centre, contact.forward) + slide(contact.forward))
                    * tyre.front_drag),
            lever(n) * hub.tyre,
            struck,
        ];
    }

    /// Steps the driveline and the wheels' spins on the tyres' forces, with the brakes' heat. Returns the torque the
    /// wheels and the crank leave on the body, N m in the car's frame.
    fn turn_wheels(
        &mut self,
        open: &Opening,
        control: &CarControl,
        probes: &[Probe; 4],
        hubs: &[HubStep; 4],
        contacts: &[Contact; 4],
    ) -> Vec3 {
        let dt = open.dt;
        let v_forward = self.vel_cg.dot(open.r * Vec3::X);
        let radii: [f32; 4] = std::array::from_fn(|i| self.rolling_radius(i));
        let forward_forces = contacts.map(|c| c.tyre.forward);
        let rolling_moments: [f32; 4] = std::array::from_fn(|i| {
            // An obstacle's friction turns the wheel too; the body takes that force at its point, below.
            let left = open.r * probes[i].pose.spin_axis * self.corners[i].side;
            contacts[i].tyre.rolling_moment + left.dot(hubs[i].struck.on_hub)
        });
        let brake_max: [f32; 4] = std::array::from_fn(|i| {
            if i < 2 && self.effects.front_brake_circuit_gone {
                0.0
            } else {
                self.corners[i].brake_max_torque * self.corners[i].disc.mu_scale() * self.brake_unit[i]
            }
        });
        let mut inertias: [f32; 4] = std::array::from_fn(|i| self.corners[i].wheel_inertia);
        for i in self.driveline.live() {
            inertias[i] += self.driveline.output_inertia();
        }
        let spins: [f32; 4] = std::array::from_fn(|i| self.wheels[i].spin);
        let rear_mu = 0.5 * (self.corners[2].disc.mu_scale() + self.corners[3].disc.mu_scale());
        self.drive_state.set_air(open.air);
        let crank = self.crank_momentum_iso();
        let next_spins = self.drive_state.step(
            &self.driveline,
            dt,
            control,
            &spins,
            &inertias,
            &forward_forces,
            &rolling_moments,
            &radii,
            &brake_max,
            self.handbrake_rear * rear_mu,
            v_forward,
        );
        // A wheel carries H = I spin axis, and so does the crank. Subtract their change from the external torque about
        // the sprung centre. Patch forces already act at the contact point (`body_loads`). Rolling
        // resistance is an additional external couple, so its share of spin loss cancels.
        // The gearbox's output has no known axis: its reflected inertia stays
        // in the shaft solve. Hub damage wobble affects the tyre contact alone.
        // Exact endpoints in the body frame, plus the gyroscopic transport of the mean momentum at the body's opening
        // angular velocity.
        let omega = self.ang_vel;
        let change = |h0: Vec3, h1: Vec3| (h1 - h0) / dt + omega.cross((h0 + h1) * 0.5);
        let mut spin_torque = -change(crank, self.crank_momentum_iso());
        for i in 0..4 {
            let c = &self.corners[i];
            let old_arg = self.kin_arg(i, open.rack_prev, |j| open.travels[j]);
            let new_arg = self.kin_arg(i, open.rack, |j| self.wheels[j].travel);
            let mut old_axis = c.kin.at(open.travels[i], old_arg).spin_axis * c.side;
            if let Some(b) = &c.bushing {
                old_axis = b.previous_turn * old_axis;
            }
            let new_axis = c.pose(self.wheels[i].travel, new_arg).spin_axis * c.side;
            let h0 = old_axis * spins[i] * c.wheel_inertia;
            let h1 = new_axis * next_spins[i] * c.wheel_inertia;
            spin_torque += new_axis * contacts[i].tyre.rolling_moment - change(h0, h1);
            if c.kin.source == Source::LiveAxle {
                // What turned the wheel past its brake, the road and its own inertia.
                self.axle_drive[i] = c.wheel_inertia * (next_spins[i] - spins[i]) / dt + forward_forces[i] * radii[i]
                    - rolling_moments[i]
                    + self.drive_state.brake_torque()[i];
            }
        }
        // A held brake may use only part of its available torque.
        for (i, work) in self.drive_state.brake_work().into_iter().enumerate() {
            self.corners[i].disc.step_work(dt, work, v_forward, self.air_c);
            self.tyres[i].rim_heat(f64::from(self.corners[i].disc.radiated));
        }
        for (wheel, &spin) in self.wheels.iter_mut().zip(&next_spins) {
            wheel.spin = spin;
            wheel.roll = (wheel.roll + spin * dt).rem_euclid(20.0 * std::f32::consts::PI);
        }
        spin_torque
    }

    /// The force on the sprung body and its torque about the sprung centre, world: its weight, what the hubs pass on and
    /// the air's.
    fn body_loads(
        &mut self,
        open: &Opening,
        probes: &[Probe; 4],
        hubs: &[HubStep; 4],
        contacts: &[Contact; 4],
    ) -> (Vec3, Vec3) {
        let r = &open.r;
        // Balance each hub as a moving mass. The external road force acts at
        // the patch. Gravity less the hub's acceleration acts at the hub.
        // The residual goes through the suspension to the sprung body.
        let mut force = -Vec3::Z * (self.sprung_mass * defaults::GRAVITY);
        let mut torque = Vec3::ZERO;
        for i in 0..4 {
            let (hub, contact) = (&hubs[i], &contacts[i]);
            let n = probes[i].normal;
            let f = contact.tangential() + n * hub.tyre;
            let arm = probes[i].centre_world;
            let patch = arm - n * self.wheels[i].loaded_radius;
            let ahead = contact.forward * contact.tyre.front_drag;
            force += f + ahead + hub.struck.force;
            torque += patch.cross(f) + arm.cross(ahead) + hub.struck.moment;
            // Relative velocity endpoints include the hard travel stops. Transport
            // the mean velocity with the carrier, using the same rigid acceleration
            // as advance_hubs. No axis is assumed to be world vertical.
            let v0 = *r * hub.opening;
            let v1 = probes[i].hub_velocity(r, probes[i ^ 1].rate) + *r * self.corners[i].hub_motion();
            let acceleration = self.acc
                + self.alpha_world.cross(arm)
                + open.omega.cross(open.omega.cross(arm) + v0 + v1)
                + (v1 - v0) / open.dt;
            let reaction = -self.corners[i].unsprung_mass * (acceleration + Vec3::Z * defaults::GRAVITY);
            force += reaction;
            torque += arm.cross(reaction);
            // The aligning moment about the ground normal (through the contact).
            torque += n * contact.tyre.moment_up;
            if let Some(model) = &mut self.bushings[i / 2] {
                // Use the hub balance above, relative to static alignment. The next implicit
                // mount solve supplies its own inertia, so remove that part of the reaction.
                let c = &self.corners[i];
                let b = c.bushing.as_ref().unwrap();
                let inertia = (b.velocity.translation - b.opening) * (c.unsprung_mass / open.dt);
                let force = r.transpose() * (f + ahead + hub.struck.force + reaction) + inertia
                    - Vec3::Z * model.preload[i % 2];
                // The bearing frees spin. Only the caliper and a live axle's drive reaction
                // transmit spin-axis torque. The live axle also carries the propeller shaft.
                let axle = probes[i].pose.spin_axis * c.side;
                let moment = (-n * self.wheels[i].loaded_radius).cross(contact.tangential())
                    + n * contact.tyre.moment_up
                    + hub.struck.on_hub;
                let moment = r.transpose() * moment;
                let carried = self.drive_state.brake_torque()[i] - self.axle_drive[i];
                let moment = moment + axle * (carried - axle.dot(moment))
                    - Vec3::X * (self.axle_drive[i] / self.driveline.final_drive);
                model.loads[i % 2] = Load { force, moment };
            }
        }
        let init = |i: usize| self.corners[i].kin.at(0.0, 0.0).centre;
        let axle_points = [(init(0) + init(1)) * 0.5 - self.cg_iso, (init(2) + init(3)) * 0.5 - self.cg_iso];
        let (aero_force, aero_torque) = crate::aero::forces(
            &self.aero,
            open.air.density(),
            self.vel_cg.dot(*r * Vec3::X),
            self.vel_cg.dot(*r * Vec3::Y),
            r,
            axle_points,
        );
        (force + aero_force, torque + aero_torque)
    }

    /// Moves the body on `force` and `torque` (world, the torque about the sprung centre) and the wheels' and the crank's
    /// torque (the car's frame), semi-implicit Euler: velocities, then positions and orientation.
    fn move_body(&mut self, open: &Opening, force: Vec3, torque: Vec3, spin_torque: Vec3) {
        let (dt, r) = (open.dt, open.r);
        let dv = force * (dt / self.sprung_mass);
        self.vel_cg += dv;
        self.acc = (self.vel_cg - self.vel_last) / dt;
        let torque_body = r.transpose() * torque + spin_torque;
        let inertia = Vec3::from_array(self.inertia);
        let gyro = self.ang_vel.cross(inertia * self.ang_vel);
        let alpha = (torque_body - gyro) / inertia;
        self.ang_vel += alpha * dt;
        self.alpha_world = r * (self.ang_vel - self.ang_last) / dt;
        // The hub loads are means over N substeps. Integrate their mean acceleration
        // over the same N semi-implicit drifts: the mean velocity is the end
        // velocity less (N-1)/(2N) of this step's kick. External impulses are
        // already in the opening velocities and take the full drift.
        let lag = 0.5 * (1.0 - 1.0 / HUB_SUBSTEPS as f32);
        self.pos_cg += ((self.vel_cg - dv * lag) * dt).as_dvec3();
        let omega = r * (self.ang_vel - alpha * (dt * lag));
        if omega.length() * dt > 1e-12 {
            self.quat = (turn::by((omega * dt).as_dvec3()) * self.quat).normalize();
        }
        self.vel_last = self.vel_cg;
        self.ang_last = self.ang_vel;
    }
}

/// The surface under `hit`: its two tags' reads and their blend (the first whole at blend 0; a road's at the world's
/// water there, `notes/water.md`), with `water_met` of the standing water still before the wheel.
fn surface_under(world: &dyn WorldQuery, hit: &GroundHit, water_met: f32) -> Surface {
    let read = hit.surface_tags.map(|tag| world.surface_at(tag, hit));
    let b = hit.surface_blend.clamp(0.0, 1.0);
    Surface {
        class: read.map(|s| s.class),
        blend: b,
        // The static level alone: what a slide loses is the tyre's own (its grip table's locked column, from published
        // locked-wheel data), and the material's kinetic level on top would count it twice.
        friction: read.map(|s| s.friction_static),
        wetness: read.map(|s| s.wetness.clamp(0.0, 1.0)),
        soil_depth: read.map(|s| s.soil_depth),
        water_depth: hit.water_depth.map(|h| h * water_met),
        resistance: read[0].resistance * (1.0 - b) + read[1].resistance * b,
    }
}
