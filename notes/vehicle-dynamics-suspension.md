# Vehicle dynamics: body, suspension and steering references (ours, research)

References for our own car physics' body/suspension/steering (`notes/physical-car.md` slices 1-5). New sources are in
`~/rerbr-dev/references/vehicle/sources/<author-year-slug>/` (never committed; this note cites the slug). Nothing here
is quoted at length. "Core" below is `rbr_car_spec::car` v3 (`notes/physical-car.md` "Spec fields per subsystem").

## Already in the tyre library (`~/rerbr-dev/references/tyre-night/sources`)

- `pacejka-book`: chapter 8 "In-Plane Model of Suspension and Wheel/Tyre Assembly" is in the contents only; chapters
  6 and 8-12 were not converted, so no suspension kinematics is actually there.
- `wong-theory-ground-vehicles`: §7.2.2 quarter-car numerical methods is in the contents only; the converted pages
  do not include it.
- `gent-walter-2006`: wheel-hop resonance (§5.2): unsprung mass 40-50 kg on modern passenger cars, wheel-hop
  10-20 Hz, damping ratio 0.2-0.4; tyre stiffness and vehicle spring form the composite spring.
- `cossalter-motorcycle-dynamics`: worked quarter-car numbers (motorcycle): body mode 1.58 Hz, wheel-hop mode
  18.15 Hz with tyre stiffness 180 kN/m and unsprung mass 15 kg.
- `croft-white-2006-cranfield`: WRC car on a K&C rig (Appendix B: pitch/roll from spring rates; Appendix C: model
  parameters, see §7); rear-axle compliance toe change < 0.1 deg even at high force on the WRC test car.
- `krueger-2007-auburn`: load transfer split into geometric (through the front/rear roll centres) and elastic
  parts; load transfer exists even with a very stiff or no suspension.
- `dominy-richardson-2004`: WRC simulation car table: 1300 kg, wheelbase 2.5 m.
- `fia-261-2023`: Rally2 minimum weight 1230 kg; rim masses 8.6 kg (6.5x15) / 8.9 kg (8x18).
- `hindiyeh-2013-thesis`: bicycle-model parameter table (mass, axle distances, yaw inertia fitted, not measured).
- In git: `notes/ac-physics-suspension.md` is the existing distillation of AC's linkage suspension and NGP's strut
  (kind tables, AC rates at 333 Hz, NGP's one-coordinate step, the K&C-table recommendation and its validation
  against rustyAC); `notes/physical-car.md` slice 5 fixes the kinematics interface this note feeds.

## 1. Suspension kinematics from hardpoints

Model options, simplest to fullest:

- (a) Fixed-direction vertical corner (current `rerbr-car-physics`): hub constrained to the body's vertical through
  the `at_init` hub; element force's vertical component (strut axis at init x force) is the load. No camber/toe
  change, no jacking from lateral force. [notes/physical-car.md slice 1-2]
- (b) Prescribed curves: camber, toe, track and hub lateral/longitudinal offset as 1-D functions of wheel travel
  (and rack travel at the front), plus a scalar motion ratio. Enough for ride/handling trends; force path still
  needs the path direction, which (b) can supply as dP/dz of the prescribed hub path.
  [urrutia-2011-mcpherson-kinematics, chen-tsai-lai-2012-strut-sla-roll-centre]
- (c) Hardpoint linkage solved per corner (the slice-5 plan): rods are fixed-length constraints between chassis and
  upright points; the upright has 1 DOF (independent corner) driven by travel, +1 with steering (tie rod).
  [george-ray-2018-multilink-kinematics, projectchrono-development-suspension-templates]
- (d) Full multibody with compliant bushings (AC's ODE joints, Chrono's constraint bodies): hub gets its own mass
  and inertia, compliance is physical. Cost and a new integrator; not needed for the closeness tests.
  [notes/ac-physics-suspension.md §1, projectchrono-development-suspension-templates]

Equations (plain text; z is wheel travel up/compression, q the corner's coordinates):

- Rod constraint, per rod i: |P_hub + R_hub p_i - P_chassis_i| = L_i, with L_i fixed from the design pose.
  [george-ray-2018-multilink-kinematics, urrutia-2011-mcpherson-kinematics]
- Mobility: a spatial independent corner needs 5 independent rod constraints for 1 DOF (double wishbone: 4 arm rods
  + track rod; strut: 2 lower rods + slider + ball + track rod); a semi-trailing arm is two rods sharing one pivot
  axis, still 1 DOF. [george-ray-2018-multilink-kinematics §2.1, urrutia-2011-mcpherson-kinematics §5-6]
- Pose: solve the constraints at each z (and rack offset r at steered corners) for hub position P(z,r) and
  orientation R(z,r); camber gamma = inclination of the wheel plane in the front view, toe = its yaw in the top
  view, both read off R. [george-ray-2018-multilink-kinematics §3.3, chen-tsai-lai-2012-strut-sla-roll-centre]
- Path direction and force path (virtual work): hub velocity v = J qdot with J = dP/dq (for 1 DOF, J = dP/dz, a
  3-vector, not vertical in general); the generalised force is Q = J^T F_tyre, and an element force F_e along its
  own line u_e contributes Q_e = (dl_e/dz) F_e, where l_e(q) is the element's current length between its mounts.
  [george-ray-2018-multilink-kinematics, notes/ac-physics-suspension.md §2-3]
- Motion ratio and wheel rate: r_e = dl_e/dz (element shortening per unit hub rise; the core's
  `motion_ratio_at_init` is its reciprocal for the strut, dz/dl at init, 1.05-1.30 over the 42 packs).
  Wheel rate k_z = k_e r_e^2, wheel damping c_z = c_e r_e^2 (virtual work: F_e dl_e = F_z dz).
  [chen-tsai-lai-2012-strut-sla-roll-centre, notes/physical-car.md slice 2]
- Instant centre (planar case only): in the front view, the instant centre is the intersection of the upper and
  lower arm lines; the roll centre is where the line from the instant centre to the contact patch centre crosses
  the car centre plane. [george-ray-2018-multilink-kinematics §4.1, chen-tsai-lai-2012-strut-sla-roll-centre]
- Roll centre, spatial case: do not transfer the planar construction. The roll (moment) centre is the instant
  centre of the sprung mass in roll motion; finite-difference methods (dY/dZ, virtual position, screw-axis offset)
  agree with multibody models where the planar Kennedy construction errs on spatial suspensions.
  [george-ray-2018-multilink-kinematics abstract, §4.2, §5-6]
- K&C practice: the camber/toe/track curves and both roll centres are measured or simulated as tables over travel
  (parallel/opposite travel, roll, and force events separately); "geometric" roll centre comes from travel alone,
  "force" roll centre under lateral force differs once compliance acts.
  [jing-2017-kinematic-compliance-test table, wendeberg-2013-kc-correlation, chen-tsai-lai-2012-strut-sla-roll-centre]
- ADAMS/Car-style correlation: a hardpoint model is fitted so its simulated K&C events match rig measurement
  (HEEDS optimisation against ADAMS/Car events in the Volvo study); our table build from hardpoints is the same
  object without the optimisation step. [wendeberg-2013-kc-correlation]
- Simulator templates: Project Chrono's Chirono vehicle module models DWB, MacPherson and multi-link as bodies plus
  constraints from hardpoints, with spring/shock as separate force elements (TSDA links) between their mounts and
  report outputs for forces and geometry; that is option (c)/(d), not tables.
  [projectchrono-development-suspension-templates]
- AC's documented-in-repo approach: rods as ODE distance joints at 333 Hz, spring force vertical at the wheel for
  DWB/multi-link (wheel rates, no motion ratio), along the strut for STRUT (real motion ratio); tyre forces reach
  the body only through the joint constraint forces, so jacking/anti-geometry come from the linkage.
  [notes/ac-physics-suspension.md §1]

Per-kind facts the table build must reproduce:

- MacPherson strut: lower arm + strut slider; camber gain in bump is negative but modest and asymmetric (measured
  on the repo's probe cars: +50 mm bump gives about -0.3 to -0.5 deg camber, -50 mm droop +1.0 to +1.2 deg, caster
  makes it asymmetric); toe change with travel comes from the track-rod geometry (bump steer).
  [urrutia-2011-mcpherson-kinematics §6-7, notes/ac-physics-suspension.md §6]
- Double wishbone / short-long arm: camber gain set by the arm-length difference and inclination; roll camber gain
  (camber relative to the road in body roll) is the design target, and roll-centre height migrates with parallel
  travel and steering (strut/SLA example: roll-centre height 209 mm at ride height in that car, varying strongly
  over +-50 mm travel and steer). [chen-tsai-lai-2012-strut-sla-roll-centre, urrutia-2011-mcpherson-kinematics §6]
- Trailing arm: with a lateral pivot axis, camber change is ~0 and toe change comes only from pivot-axis yaw:
  d(toe)/dz approx sin(axis yaw angle)/arm length; semi-trailing arms angle the axis deliberately for toe-in in
  bump. [urrutia-2011-mcpherson-kinematics §6]
- Swing axle: camber change = dz/arm length per wheel (the NGP Escort Mk II packs fit 1.06 m arms this way; a real
  beam instead keeps both wheels square in heave). [notes/ac-physics-suspension.md §8]
- Live axle: two coordinates (heave, roll), both wheels move together; a Panhard rod puts the axle centre on an arc
  of the rod radius (lateral shift approx dz^2/(2L) second-order, plus roll steer from rod inclination), a Watts
  linkage holds lateral position near-constant; no camber/toe of its own in heave.
  [urrutia-2011-mcpherson-kinematics §6, notes/ac-physics-suspension.md §1, §4]

Parameters needed vs core:

- Has: strut geometry per corner (`lower_arm_pivot/axis/length`, `top_mounts`, `rack_end`, `rack_axis`,
  `tie_rod_length`, `platform_height`, `axle_inclination`, `at_init` pose, derived `motion_ratio_at_init`) — enough
  to rebuild the NGP strut's pose function exactly; `axle_geometry[kind, track, hardpoints]` for AC-type sources
  (left wheel hardpoints, mirrored). [notes/physical-car.md "Spec fields per subsystem", crates/rbr-car-spec/src/parts.rs]
- Missing for hardpoint solving from NGP packs: the strut fit's own frame (`StrutDim*`, `vecStrutHub*_SF`) stays in
  `ngp.*`, so an NGP pack's table must come from its fitted strut pose function, not from source hardpoints; DWB
  sources need the spring/damper mount points (element line) which the core does not state (rates are along the
  element, whose mounts are absent except for the strut foot/top). [notes/physical-car.md "Spec fields per subsystem"]
- Missing everywhere: bush compliance (K&C force events need deg/kN and mm/kN tables); static toe as a field (toe
  comes from geometry/rack-end position; `axles[a].static_camber_deg` exists, toe does not — it is inside
  `at_init`/hardpoints today). [jing-2017-kinematic-compliance-test, wendeberg-2013-kc-correlation]

## 2. Unsprung mass, wheel hop, and integrating a stiff tyre spring

- Standard quarter car: sprung mass ms on spring ks + damper cs to unsprung mass mu; mu on tyre spring kt (+ct) to
  the road. Equations: ms z_s'' = -ks(z_s-z_u) - cs(z_s'-z_u'); mu z_u'' = ks(z_s-z_u) + cs(z_s'-z_u') - kt(z_u-z_r)
  - ct(z_u'-z_r'). Body mode ~1-1.5 Hz, wheel-hop mode ~(1/2pi) sqrt((ks+kt)/mu) ~10-20 Hz on passenger cars.
  [gent-walter-2006 §5.2, salem-2018-quarter-car ch.4, cossalter-motorcycle-dynamics]
- Typical values: mu 40-50 kg per corner (passenger car, whole corner); kt 150-250 kN/m for a loaded car tyre
  (180 kN/m in the worked example); the Aston rig ran mu = 36 kg, ks = 17.7 kN/m, kt = 119.9 kN/m at rig scale
  (its printed damper 37.5 kN s/m reads as a units slip — do not reuse). [gent-walter-2006, cossalter-motorcycle-dynamics, salem-2018-quarter-car table 4.1]
- When a massless wheel is acceptable: when the excitation is well below wheel-hop frequency and the tyre's
  vertical deflection is solved quasi-statically (loaded radius at the current spring force, as our car does).
  It fails at hop frequencies: sharp bumps and crests at speed, landing, and rough-surface grip where wheel load
  fluctuates at 10-20 Hz. [gent-walter-2006, notes/physical-car.md slice 2 tyre]
- Integration at a fixed step: the stiff element is kt on mu: omega = sqrt((ks+kt)/mu) ~ 70-90 rad/s at the values
  above, so semi-implicit Euler at dt = 7 ms (omega dt ~ 0.5-0.65) is stable; a 500 kN/m bump stop on mu ~ 40 kg
  gives omega dt ~ 0.8, inside range but worth a drop-test check; implicit damping (NGP's integrator form,
  v' = (v + m^-1 t dt)/(1 + m^-1 c dt)) removes the damper stability limit. [salem-2018-quarter-car, notes/ac-physics-suspension.md §2, §7 risks]
- Simulators: AC integrates the corner as ODE bodies at 333 Hz with soft constraints (ERP/CFM); Chrono uses
  implicit constraint dynamics; NGP integrates one travel coordinate per corner with implicit damping at 143 Hz.
  All three keep the tyre spring out of the corner integration (tyre load is a force at the hub/contact), which is
  the same separation our step should keep. [notes/ac-physics-suspension.md §1-2, projectchrono-development-suspension-templates]

Parameters vs core: `corners[w].unsprung_mass` exists (wheel + hub + arms' share); tyre vertical stiffness is the
tyre model's (loaded radius), not a corner field — consistent with the separation above. Wheel spin inertia is
missing from the core (tyre section, §5 of physical-car decisions) and is not needed for the vertical corner.

## 3. Springs, helpers, bump/droop stops, dampers

- Main spring, options: linear F = k delta; progressive F = k1 delta + k2 delta^2 (AC's form, strut and DWB alike);
  hardening cubic in rig studies. [notes/ac-physics-suspension.md §1, salem-2018-quarter-car ch.4]
- Helper (tender) spring in series with the main spring: while main-spring force is below the helper's span force
  F_span = k_h * span, the pair acts at the series rate k_h k/(k_h + k) from an extended zero; above it, the main
  spring alone at k from its own free length. This is the core's/helper's current law and NGP's.
  [notes/physical-car.md slice 2, notes/ac-physics-suspension.md §2]
- Bump stop (elastomer or polyurethane): force from engagement, options linear F = k_b delta, progressive
  F = k1 delta + k2 delta^2 (or piecewise), plus damping while engaged. AC fixes 500 kN/m where no rate is given;
  the core carries one effective rate + bump/rebound damping per corner (the packs' axle-over-corner resolution).
  [notes/ac-physics-suspension.md §1, notes/physical-car.md "Spec fields per subsystem"]
- Droop stop: same form at full extension; NGP uses 600 kN/m in every pack and it still sits in `ngp.*` (the core
  has the length, not the rate/force). [notes/physical-car.md "Spec fields per subsystem"]
- Damper, options: linear asymmetric (c_bump, c_rebound); bilinear with a knee — slow rate below a speed threshold,
  fast rate above, per direction (NGP's form and AC's `Damper::get_force`, fallbacks fast = slow, threshold 0.2 m/s
  in AC); position-sensitive (hydraulic bump stop: damping rises near full compression, the rally practice for
  landing); temperature fade (NGP only). [notes/ac-physics-suspension.md §1-2, salem-2018-quarter-car literature review ch.2]
- Where each law acts: force along the element's own line, converted to the wheel by r_e (Section 1): k_z = k_e r_e^2,
  c_z = c_e r_e^2, and the threshold speed also scales (element speed = r_e * hub speed). The core's rates are all
  along-the-strut already; a DWB source's wheel rates enter as an equivalent element at r_e = 1, stated explicitly.
  [notes/car-model.md "Principles", notes/physical-car.md slice 2]
- Rally damper practice, qualitative only from public pages: monotube dampers with wide adjustment (bump/rebound,
  low/high speed stages on multi-way units), long travel and hydraulic bump-stop behaviour are product features,
  but no public dyno curves or travel/spring numbers were fetchable (manufacturer pages are JS catalogues without
  data). Our quantitative rally damper data remains the 42 NGP packs' bilinear values in the core.
  [reiger-technology-page]

Parameters vs core: has spring rate + free length, helper span/rate, bump/droop lengths, one effective bump rate
and bump/rebound stop damping, bump/rebound/fast-bump/fast-rebound damping with thresholds. Missing: bump-stop
progressive shape (one rate only), droop-stop rate, damper curves beyond bilinear (no position-sensitive stage),
damper fade (NGP-only, deliberately dropped). [notes/physical-car.md "Spec fields per subsystem"]

## 4. Anti-roll bars

- Torsion-bar rate: a bar of length L_t, polar moment J = pi/32 (d_o^4 - d_i^4) (solid: pi d^4/32), shear modulus G
  has torsional stiffness K_t = G J / L_t (N m/rad). Long, thin middle = soft; the arms/levers set the ends'
  travel-to-twist ratio. [toblar-leitner-heckmann-2019-anti-roll-bar (bar as torsional spring; flexible-body detail there)]
- At the drop links: twist = (delta_L - delta_R)/a for lever arm a (both ends, small angles), so the link rate per
  metre of travel difference is k_link = K_t / a^2; through a link motion ratio r_b = d(delta_link)/dz the wheel
  rate (force per metre of hub-travel difference) is k_arb,z = k_link r_b^2 — the same r^2 rule as springs.
- Axle roll stiffness: K_phi,axle = 0.5 * track^2 * (k_z,spring + k_z,arb_per_corner_from_centre), equivalently
  K_phi,arb = k_arb,z * track^2 with k_arb,z defined per travel difference. Keep one definition in code; the
  factor-of-two traps are all in the definition, not the physics.
  [george-ray-2018-multilink-kinematics §3.4 (roll stiffness in load transfer), toblar-leitner-heckmann-2019-anti-roll-bar]
- Balance: the elastic part of lateral load transfer splits by roll-stiffness share, sigma_i contains
  c_phi_i/(c_phi_1 + c_phi_2 - m g h) (h = CG height above the roll axis); raising rear share moves ΔFz rearward,
  saturating the rear tyres sooner — toward oversteer. The geometric part goes through the roll-centre heights.
  [george-ray-2018-multilink-kinematics eq. 3.6, krueger-2007-auburn]
- Detail levels: a 4x4 vertical stiffness at the four mounts suffices for vehicle-dynamics use; flexible-body modes
  matter for NVH (first bar mode ~62 Hz in the DLR example, modes above ~6 changing the static rate negligibly).
  [toblar-leitner-heckmann-2019-anti-roll-bar]
- Simulators: AC applies F = k (y_R - y_L) on hub heights in body coordinates (wheel-rate meaning, no geometry);
  NGP applies -k (travel_1 - travel_2) along the strut with one step of lag. The core's `axles[a].anti_roll_bar`
  follows NGP's meaning (per metre of element travel difference); its motion ratio/unit conversion to wheel rates
  is unsettled and must be fixed when the table lands. [notes/ac-physics-suspension.md §1-2, notes/physical-car.md "Spec fields"]

## 5. Steering

- Rack to wheel angle: delta_wheel approx rack_travel / l_arm,eff per side (l_arm = steering-arm length, corrected
  by the tie-rod geometry in the linkage solve — the table gives d(delta)/d(rack) directly, inner != outer).
  [george-ray-2018-multilink-kinematics §6.2, notes/ac-physics-suspension.md §1]
- Ackermann: ideal (100%) when cot(delta_outer) - cot(delta_inner) = track/wheelbase; percent Ackermann compares
  the actual inner-outer difference to ideal. Knuckle/rack geometry sets it (rack placement fore/aft of the axis,
  arm angle); rally cars run low or even parallel/anti-Ackermann at speed (measured on repo probe cars: Escort
  37.6/32.3 deg at full lock; Celica 37.5/38.4 — parallel). [tagesson-2014-truck-steering §2.1, notes/ac-physics-suspension.md §6]
- Kingpin inclination (sigma, ~5 deg on trucks in Tagesson's account; cars similar order) and caster (tau, ~5 deg
  trucks at standstill) define the steer axis with the top/bottom mounts or ball joints; together with arm geometry
  they give mechanical (caster) trail t_m at the ground and scrub radius r_s (steer-axis offset at ground).
  [tagesson-2014-truck-steering §2.1.1-2.1.2, tahmasebi-2014-steering-ffb §2.5]
- Aligning torque path (FFB): per tyre Mz = Fy (t_p + t_m) with pneumatic trail t_p from the tyre model and t_m from
  caster geometry; longitudinal force adds Fx * (scrub/trail terms about the inclined axis). About the (inclined)
  steer axis the moment is what the rack feels: F_rack = sum_i M_axis,i / l_arm,i, steering-wheel torque =
  F_rack * rack_travel_per_turn / (2 pi) (before assistance/friction). Self-aligning torque peaks before Fy peaks
  (t_p shrinks past saturation), which is the FFB falloff cue. [tahmasebi-2014-steering-ffb §2.5.4]
- Steering compliance: tie-rod/bush compliance appears in K&C as toe/camber change per kN lateral/longitudinal
  force (deg/kN tables); on the WRC test car rear compliance toe stayed < 0.1 deg — negligible there, not
  everywhere. [jing-2017-kinematic-compliance-test, croft-white-2006-cranfield, wendeberg-2013-kc-correlation]
- Caster/KPI also move with travel and pitch (caster falls under braking pitch; KPI turns travel into track/camber
  change) — all of which the hardpoint table gives for free once the steer axis is in it.
  [tagesson-2014-truck-steering, chen-tsai-lai-2012-strut-sla-roll-centre]

Parameters vs core: has steering-wheel lock (rad, one side), rack travel per turn, rack ends/tie rods/rack axis per
corner, and `ratio` as stated by a source. Missing: column inertia/friction and power assistance (FFB-side, in
`ngp.*` today); kingpin/caster/trail/scrub are not fields — derivable from `top_mounts` + upper/lower arm hardpoints
where present (AC sources), and from the fitted strut axis where not (NGP packs). [notes/physical-car.md "Spec fields"]

## 6. Body: inertia, CG height, torsional stiffness

- Box-formula estimate (Previati et al., fitted on European-market cars): the solid-parallelepiped inertia scaled
  by one coefficient per axis — J_xx = k_xx m (w^2 + h_r^2)/12, J_yy = k_yy m (l^2 + h_r^2)/12,
  J_zz = k_zz m (l^2 + w^2)/12 with length l, width w, roof height h_r; IC cars: k = 0.757 / 0.823 / 0.852
  (a single k = 0.85 also fits their earlier IC database); residuals are of order 10-20% per car.
  [previati-mastinu-gobbi-2024-inertia §6, table 8]
- CG height: CGz correlates with roof height alone: CGz = 0.375 h_r (IC), 0.329 h_r (BEV);
  ~70% of cars within +-20 mm, all non-outlier cars within +-50 mm. Hypercars sit below the line.
  [previati-mastinu-gobbi-2024-inertia §5]
- More complex power-law regressions (J_ii = 10^k l^a w^b h_r^c m^d, the pre-1998 US-database form they cite) fit
  barely better and mostly with insignificant exponents — the simple box form generalises as well.
  [previati-mastinu-gobbi-2024-inertia §6 "Comparison with More Complex Formulae"]
- For our cars this is gap-fill only: NGP packs state mass, diagonal inertia and CG directly in the core; the
  regressions serve AC/published-data cars and sanity checks. Products of inertia: none in packs, none estimated
  here. [notes/physical-car.md "Spec fields per subsystem"]
- Chassis torsional stiffness: no quantitative source was retrieved in this pass; it is not cheap to model (needs a
  second body section or a twist DOF) — defer until a measurement exists. (Gap, below.)

## 7. Published rally-car data to check our numbers

- WRC test car (Croft-White thesis, 7-DOF model parameters): mass 1230 kg, wheelbase 2.6 m, track 1.55 m,
  CG-to-front-axle 1.1 m, CG height 0.4 m (their model value), yaw inertia 2700 kg m^2, wheel radius 0.33 m,
  roll-stiffness split 58% front / 42% rear. Caveat: roll-centre height/position are 0 in that table (placeholder
  for their model), so the 2700 figure should be read with §6's disagreement below.
  [croft-white-2006-cranfield appendix C]
- Same car's K&C-derived pitch/roll: pitch about -0.73 deg at 10 m/s^2 longitudinal, roll under 3 deg in their
  manoeuvres; spring rates came from the K&C rig, not published numerically. [croft-white-2006-cranfield appendix B, §3.12]
- WRC aero simulation car: 1300 kg, wheelbase 2.5 m (a modelling choice, not a measurement).
  [dominy-richardson-2004 table 2]
- Rally2 floor: minimum weight 1230 kg (the modern homologation floor our Rally2 packs should sit at/above).
  [fia-261-2023]
- Rim masses 8.6-8.9 kg (15"/18") bound the wheel/brake part of unsprung mass; a full corner (tyre+rim+disc+hub+
  arms' share) lands in the 40-50 kg passenger range of §2. [fia-261-2023, gent-walter-2006]

## Recommendation: build order for slice 5's kinematics interface

Interface (already fixed): `(element travel, rack travel) -> (hub pose, J = d(hub)/d(travel), steering axis)`, step
reads the table only. [notes/physical-car.md slice 5]

1. Table builder + interface, sourced first from the NGP strut's own analytic pose (exact today, no new core
   fields), then from `axle_geometry.hardpoints` rod-solving for AC-type sources; published-curve fallback last.
   [george-ray-2018-multilink-kinematics, projectchrono-development-suspension-templates, notes/ac-physics-suspension.md §3-4]
2. Replace the fixed vertical direction with the Jacobian force path: tyre force through J^T, element forces through
   dl_e/dz (motion ratio as a table output, not the init scalar); keep today's spring/helper/stop/damper laws
   unchanged so the closeness report attributes the change to kinematics alone.
   [notes/ac-physics-suspension.md §2-3 (NGP's fixed direction measured 7.6-16.2 deg off), notes/physical-car.md slice 5]
3. Steering through the table: per-wheel angle from rack travel (Ackermann emerges), steer axis per corner for the
   FFB path M_axis -> rack force -> wheel torque. [tahmasebi-2014-steering-ffb, tagesson-2014-truck-steering]
4. Roll/moment centres as diagnostics from the table (finite-difference dY/dZ over opposite travel), never as
   inputs; use them in the K&C dev tool, not in the step. [george-ray-2018-multilink-kinematics, jing-2017-kinematic-compliance-test]
5. Corner mass DOF (unsprung_mass exists) with implicit damping, once the force path is J-consistent; check the
   bump-stop drop test at dt = 7 ms. [gent-walter-2006, salem-2018-quarter-car]
6. ARB in wheel-travel difference through the table's r_b (settle the core field's unit conversion here); live axle
   as a (heave, roll) table with its own car-level pass. [toblar-leitner-heckmann-2019-anti-roll-bar, notes/ac-physics-suspension.md §4]
7. Compliance tables (K&C force events, deg/kN) only after 1-6, and only where a source gives them.
   [wendeberg-2013-kc-correlation, jing-2017-kinematic-compliance-test]

## Where sources disagree

- Yaw inertia of the Croft-White WRC car (2700 kg m^2) vs the box formula on its own dimensions
  (~900 kg m^2 class) vs m*a*b from its axle distances (1230 x 1.1 x 1.5 = 2030): the thesis value is the outlier
  and its roll-centre entries are placeholders, so treat that table as model calibration, not measurement.
  [croft-white-2006-cranfield appendix C, previati-mastinu-gobbi-2024-inertia §6]
- Roll centre: planar instant-centre construction vs spatial finite-difference/screw methods disagree exactly
  where steering, caster or inclined arms exist; the spatial methods are the verified ones.
  [george-ray-2018-multilink-kinematics]
- Damper "fast stage" meaning: NGP thresholds on element speed with a hold counter, AC on hub speed with different
  fallbacks — numbers are not portable between simulators without the r_e conversion and each one's fallbacks.
  [notes/ac-physics-suspension.md §1-2]
- Inertia regressions: pre-1998 US-database power laws vs 2024 European box fits agree that simple forms suffice;
  coefficients differ (single 0.85 vs per-axis 0.76/0.82/0.85) — use per-axis for new gap-fills.
  [previati-mastinu-gobbi-2024-inertia]

## Gaps (not found in this pass)

- CarSim / VI-grade / Adams Car internal documentation: paywalled or JS-walled; simulator practice is covered by
  Project Chrono's open templates and the K&C papers instead.
  [projectchrono-development-suspension-templates, wendeberg-2013-kc-correlation]
- Assetto Corsa's official suspension documentation: not openly fetchable; the in-repo rustyAC distillation stands
  in (`notes/ac-physics-suspension.md`).
- Quantitative rally damper/spring data (dyno curves, travel, hydraulic bump-stop characteristic): no public source
  found; manufacturer pages fetched gave features without numbers. [reiger-technology-page]
- Bump-stop progressive characteristic curves and droop-stop rates as published values: forms only, no measured
  curve retrieved; the packs' effective rates remain our data.
- A dedicated live-axle kinematics treatment (textbook chapter): covered by generic rod solving + the AC beam
  model in-repo, not by a retrieved source. [urrutia-2011-mcpherson-kinematics, notes/ac-physics-suspension.md §1]
- Chassis torsional stiffness values/model: nothing retrieved; deferred (§6).
- The NHTSA inertia database itself: not retrieved; Previati et al. 2024's regressions (which discuss the older
  US formulae) are used instead. [previati-mastinu-gobbi-2024-inertia]
