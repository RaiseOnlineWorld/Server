//! A report as text.

use crate::report::{Report, ZoneReport};
use std::collections::BTreeMap;
use std::fmt::Write as _;

impl Report {
    /// The report as text.
    pub fn text(&self) -> String {
        let mut out = String::new();
        let p = &self.parameters;
        let _ = writeln!(
            out,
            "{}: {} players per zone, seed {}, {} moves/s, {} {}, {} processors{}{}",
            p.scenario,
            p.players,
            p.seed,
            p.moves_per_s,
            self.machine.os,
            self.machine.arch,
            self.machine.processors,
            if self.machine.release {
                ""
            } else {
                ", DEBUG BUILD: the times prove nothing"
            },
            if self.stopped_early {
                ", STOPPED EARLY by the time limit"
            } else {
                ""
            },
        );
        for zone in &self.zones {
            zone.write_text(&mut out);
        }
        if let Some(m) = &self.memory {
            let _ = writeln!(
                out,
                "\nmemory per player: {} KiB (the simulated client included)",
                m.per_player_bytes / 1024
            );
        }
        if let Some(s) = &self.saves {
            let _ = writeln!(
                out,
                "\n{} final saves in {}: {} each, {} failed, at most {} at once \
                 ({} samples, pool {}, queue {})",
                s.characters,
                ms(s.total_ns),
                ms(s.per_save_ns),
                s.failed,
                s.most_at_once,
                s.samples,
                s.pool_connections,
                s.queue_capacity
            );
        }
        out
    }
}

/// Nanoseconds as milliseconds with three digits.
pub fn ms(ns: u64) -> String {
    format!("{}.{:03} ms", ns / 1_000_000, ns / 1_000 % 1_000)
}

/// Every map entry, the one with the highest `key` first.
pub fn by_weight<V>(map: &BTreeMap<String, V>, key: impl Fn(&V) -> u64) -> Vec<(&String, &V)> {
    let mut rows: Vec<(&String, &V)> = map.iter().collect();
    rows.sort_by_key(|(_, v)| std::cmp::Reverse(key(v)));
    rows
}

impl ZoneReport {
    fn write_text(&self, out: &mut String) {
        let h = &self.happened;
        let _ = writeln!(
            out,
            "\n== {}: {} ticks, p50 {}, p99 {}, max {}, {} over the period",
            self.zone,
            self.ticks,
            ms(self.tick.p50_ns),
            ms(self.tick.p99_ns),
            ms(self.tick.max_ns),
            self.overruns
        );
        let _ = writeln!(
            out,
            "   {} players see {} each, {} hurt, {} dead; {} monsters; {} item transactions, {} saves; \
             {} B/s per player",
            h.players,
            h.mean_visible,
            h.hurt_players,
            h.dead_players,
            h.monsters,
            h.item_transactions,
            h.saves,
            self.bytes_per_player_per_s
        );
        let _ = writeln!(
            out,
            "   peaks: inbound {}, tcp queue {}, udp queue {}, in flight {}; stalls {}, refused \
             inputs {}, closed {}, without output {}",
            self.peaks.inbound_queue,
            self.peaks.tcp_queue,
            self.peaks.udp_queue,
            self.peaks.packets_in_flight,
            h.reliable_stalls,
            h.refused_inputs,
            h.closed_connections,
            h.players_without_output
        );
        if let Some(blocks) = self.heap_blocks_per_tick {
            let _ = writeln!(out, "   heap blocks per tick: {blocks}");
        }
        let _ = writeln!(
            out,
            "   part of the tick        p50           p99           max"
        );
        for (name, s) in by_weight(&self.parts, |s| s.p99_ns) {
            let _ = writeln!(
                out,
                "   {name:<22} {:>13} {:>13} {:>13}",
                ms(s.p50_ns),
                ms(s.p99_ns),
                ms(s.max_ns)
            );
        }
        let _ = writeln!(out, "   request                          count   ns each");
        for (name, r) in by_weight(&self.requests, |r| r.count.saturating_mul(r.mean_ns)) {
            let _ = writeln!(out, "   {name:<30} {:>8} {:>9}", r.count, r.mean_ns);
        }
        let _ = writeln!(
            out,
            "   sent                          messages        bytes   encoding"
        );
        for (name, t) in by_weight(&self.tcp, |t| t.bytes) {
            let _ = writeln!(
                out,
                "   {name:<28} {:>9} {:>12} {:>10}",
                t.messages,
                t.bytes,
                ms(t.encode_ns)
            );
        }
        for (name, u) in by_weight(&self.udp, |u| u.bits) {
            let _ = writeln!(
                out,
                "   {name:<28} {:>9} {:>12}",
                u.bunches,
                u.bits.div_ceil(8)
            );
        }
    }
}
