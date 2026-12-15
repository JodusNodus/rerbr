//! The closeness report (ours): per pairing × car × test × metric the physical car's value, NGP's,
//! the delta, the noise floor, the tolerance `max(band, 3 × floor)` and pass/fail (decision 1's bar:
//! 90 % of car × metric pairs pass and no car fails a whole test), with a per-subsystem summary
//! ("furthest off" = the subsystem with the most failing metrics, weighted by delta over tolerance).
//! The pairings separate chassis from tyre: `plain` our car on our brush against bare NGP, `brush`
//! the attribution pairing, both cars on our calibrated brush (NGP through the `ngp-brush` profile).

/// The engineering band for one metric: a relative share of NGP's value and/or an absolute amount
/// (0 for neither). The tolerance is `max(rel·|ngp|, abs, 3·floor)`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Band {
    pub rel: f64,
    pub abs: f64,
}

impl Band {
    pub const fn rel(rel: f64) -> Self {
        Band { rel, abs: 0.0 }
    }
    pub const fn abs(abs: f64) -> Self {
        Band { rel: 0.0, abs }
    }
}

/// One car × test × metric row.
#[derive(Clone, Debug)]
pub struct Row {
    pub pairing: String,
    pub car: String,
    pub test: String,
    pub metric: String,
    pub unit: String,
    pub subsystem: String,
    pub ours: Option<f64>,
    pub ngp: Option<f64>,
    pub floor: f64,
    pub band: Band,
}

impl Row {
    /// The delta |ours − ngp|, if both values exist.
    pub fn delta(&self) -> Option<f64> {
        match (self.ours, self.ngp) {
            (Some(a), Some(b)) => Some((a - b).abs()),
            _ => None,
        }
    }

    /// `max(band, 3 × floor)` (decision 1).
    pub fn tolerance(&self) -> f64 {
        let band = match self.ngp {
            Some(n) => (self.band.rel * n.abs()).max(self.band.abs),
            None => self.band.abs,
        };
        band.max(3.0 * self.floor)
    }

    /// Whether the pair passes its tolerance (a missing value fails).
    pub fn pass(&self) -> bool {
        match self.delta() {
            Some(d) => d <= self.tolerance(),
            None => false,
        }
    }

    /// Delta over tolerance for ranking (missing values rank worst).
    pub fn ratio(&self) -> f64 {
        match self.delta() {
            Some(d) => {
                let t = self.tolerance();
                if t > 0.0 {
                    d / t
                } else if d == 0.0 {
                    0.0
                } else {
                    f64::INFINITY
                }
            }
            None => f64::INFINITY,
        }
    }
}

/// The report's rows plus its run metadata (the aids, the world choice and the floor's recipe,
/// recorded as the note requires).
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub rows: Vec<Row>,
    pub pairings_note: String,
    pub aids: String,
    pub world: String,
    pub noise: String,
    pub place: String,
    /// The pairing the headline bar counts (empty: every row).
    pub headline: String,
}

impl Report {
    /// The rows the headline bar counts: the headline pairing's, else all.
    pub fn bar_rows(&self) -> Vec<&Row> {
        self.rows.iter().filter(|r| self.headline.is_empty() || r.pairing == self.headline).collect()
    }

    /// The bar's share: car × metric pairs passing (the headline pairing's).
    pub fn pass_share(&self) -> f64 {
        let rows = self.bar_rows();
        if rows.is_empty() {
            return 1.0;
        }
        rows.iter().filter(|r| r.pass()).count() as f64 / rows.len() as f64
    }

    /// The pairings present, in first-appearance order.
    pub fn pairings(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for r in &self.rows {
            if !out.contains(&r.pairing.as_str()) {
                out.push(&r.pairing);
            }
        }
        out
    }

    /// Cars that fail a whole test: every metric of one (pairing, car, test) fails.
    pub fn whole_test_failures(&self) -> Vec<(String, String, String)> {
        let mut keys: Vec<(String, String, String)> = Vec::new();
        for r in self.bar_rows() {
            let k = (r.pairing.clone(), r.car.clone(), r.test.clone());
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
        keys.into_iter()
            .filter(|(pairing, car, test)| {
                let group: Vec<&Row> =
                    self.rows.iter().filter(|r| &r.pairing == pairing && &r.car == car && &r.test == test).collect();
                !group.is_empty() && group.iter().all(|r| !r.pass())
            })
            .collect()
    }

    /// Per-subsystem summary: (subsystem, failing, total, weighted sum of delta/tolerance over its
    /// failing metrics), furthest off first (most weighted failures).
    pub fn subsystems(&self) -> Vec<(String, usize, usize, f64)> {
        let mut out: Vec<(String, usize, usize, f64)> = Vec::new();
        for r in &self.rows {
            let e = out.iter_mut().find(|(s, _, _, _)| s == &r.subsystem);
            let e = match e {
                Some(e) => e,
                None => {
                    out.push((r.subsystem.clone(), 0, 0, 0.0));
                    out.last_mut().unwrap()
                }
            };
            e.2 += 1;
            if !r.pass() {
                e.1 += 1;
                e.3 += r.ratio().min(100.0);
            }
        }
        out.sort_by(|a, b| b.3.total_cmp(&a.3));
        out
    }

    /// The worst rows by delta over tolerance.
    pub fn worst(&self, n: usize) -> Vec<&Row> {
        let mut rows: Vec<&Row> = self.rows.iter().collect();
        rows.sort_by(|a, b| b.ratio().total_cmp(&a.ratio()));
        rows.truncate(n);
        rows
    }

    /// The CSV: one row per car × test × metric.
    pub fn csv(&self) -> String {
        let mut out =
            String::from("pairing,car,test,metric,unit,subsystem,ours,ngp,delta,tolerance,floor,pass,ratio\n");
        let f = |v: Option<f64>| v.map(|x| format!("{x:.6}")).unwrap_or_default();
        for r in &self.rows {
            out.push_str(&format!(
                "{},{},{},{},{},{},{},{},{:.6},{:.6},{:.6},{},{:.4}\n",
                r.pairing,
                r.car,
                r.test,
                r.metric,
                r.unit,
                r.subsystem,
                f(r.ours),
                f(r.ngp),
                r.delta().unwrap_or(f64::NAN),
                r.tolerance(),
                r.floor,
                if r.pass() { "pass" } else { "fail" },
                r.ratio(),
            ));
        }
        out
    }

    /// The markdown summary: metadata, the bar, the subsystem ranking and the worst rows.
    pub fn markdown(&self) -> String {
        let bar_rows = self.bar_rows();
        let passed = bar_rows.iter().filter(|r| r.pass()).count();
        let mut s = String::new();
        s.push_str("# ReRBR car closeness tests\n\n");
        s.push_str(&format!("- Pairings: {}\n", self.pairings_note));
        s.push_str(&format!("- Aids on NGP: {}\n", self.aids));
        s.push_str(&format!("- Physical car's world: {}\n", self.world));
        s.push_str(&format!("- Noise floor: {}\n", self.noise));
        s.push_str(&format!("- Placement (`place`): {}\n", self.place));
        s.push_str(&format!(
            "- Bar (decision 1, pairing {}): {:.1} % of car × metric pairs pass ({}/{}; bar 90 %) and {} car × test(s) fail whole\n",
            if self.headline.is_empty() { "all" } else { &self.headline },
            self.pass_share() * 100.0,
            passed,
            bar_rows.len(),
            self.whole_test_failures().len()
        ));
        let fails = self.whole_test_failures();
        if !fails.is_empty() {
            s.push_str("- Whole-test failures:");
            for (pairing, car, test) in &fails {
                s.push_str(&format!(" {pairing} {car}/{test};"));
            }
            s.push('\n');
        }
        for pairing in self.pairings() {
            let sub = Report {
                rows: self.rows.iter().filter(|r| r.pairing == pairing).cloned().collect(),
                ..Default::default()
            };
            let passed = sub.rows.iter().filter(|r| r.pass()).count();
            s.push_str(&format!(
                "\n### Pairing {pairing}: {:.1} % pass ({passed}/{})\n\n",
                sub.pass_share() * 100.0,
                sub.rows.len()
            ));
            s.push_str("Furthest off per subsystem:\n\n");
            s.push_str("| subsystem | failing | of | weighted (delta/tolerance) |\n| --- | --- | --- | --- |\n");
            for (name, failing, total, weighted) in sub.subsystems() {
                s.push_str(&format!("| {name} | {failing} | {total} | {weighted:.1} |\n"));
            }
        }
        s.push_str("\n## Worst car × test × metric\n\n");
        s.push_str("| pairing | car | test | metric | ours | ngp | delta | tolerance | floor | ratio |\n");
        s.push_str("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n");
        for r in self.worst(15) {
            let f = |v: Option<f64>| v.map(|x| format!("{x:.4}")).unwrap_or_else(|| "-".into());
            s.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} | {:.4} | {:.4} | {:.4} | {:.2} |\n",
                r.pairing,
                r.car,
                r.test,
                r.metric,
                f(r.ours),
                f(r.ngp),
                r.delta().unwrap_or(f64::NAN),
                r.tolerance(),
                r.floor,
                r.ratio()
            ));
        }
        s.push_str("\nPer-car values, floors and pass/fail are in `car-tests.csv`.\n");
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(ours: f64, ngp: f64, floor: f64) -> Row {
        Row {
            pairing: "plain".into(),
            car: "c".into(),
            test: "accel".into(),
            metric: "t100".into(),
            unit: "s".into(),
            subsystem: "engine".into(),
            ours: Some(ours),
            ngp: Some(ngp),
            floor,
            band: Band::rel(0.04),
        }
    }

    #[test]
    fn tolerance_is_max_of_band_and_three_floors() {
        assert!((row(4.0, 4.0, 0.0).tolerance() - 0.16).abs() < 1e-12);
        assert!((row(4.0, 4.0, 0.2).tolerance() - 0.6).abs() < 1e-12, "3 x floor wins");
        assert!(row(4.1, 4.0, 0.0).pass());
        assert!(!row(4.3, 4.0, 0.0).pass());
        let report = Report { rows: vec![row(4.0, 4.0, 0.0), row(5.0, 4.0, 0.0)], ..Default::default() };
        assert!((report.pass_share() - 0.5).abs() < 1e-12);
        assert!(report.csv().contains("pass"));
        assert!(report.markdown().contains("Bar"));
    }
}
