//! Allocation-free CSV selection and the foreground/one-second FPS state.
use std::{collections::{HashMap, VecDeque}, time::{Duration, Instant}};

pub struct Fields<'a> { line: &'a str, next: usize }
impl<'a> Fields<'a> { pub fn new(line: &'a str) -> Self { Self { line, next: 0 } } }
impl<'a> Iterator for Fields<'a> {
 type Item = &'a str;
 fn next(&mut self) -> Option<Self::Item> {
  if self.next > self.line.len() { return None; }
  let start = self.next; let mut quoted = false;
  for (offset, b) in self.line.as_bytes()[start..].iter().enumerate() {
   let i = start + offset;
   if *b == b'"' { quoted = !quoted; }
   else if *b == b',' && !quoted { self.next = i + 1; return Some(&self.line[start..i]); }
  }
  self.next = self.line.len() + 1; Some(&self.line[start..])
 }
}
#[derive(Clone, Copy)]
pub struct Columns { chain: usize, interval: usize }
impl Columns {
 pub fn detect(line: &str) -> Option<Self> {
  let mut chain = None; let mut interval = None;
  for (i, field) in Fields::new(line).enumerate() {
   if field == "SwapChainAddress" { chain = Some(i); }
   if field == "msBetweenPresents" { interval = Some(i); }
  }
  Some(Self { chain: chain?, interval: interval? })
 }
 pub fn values<'a>(&self, line: &'a str) -> Option<(&'a str, f64)> {
  let mut chain = None; let mut interval = None;
  for (i, field) in Fields::new(line).enumerate() {
   if i == self.chain { chain = Some(field); }
   if i == self.interval { interval = Some(field); }
   if chain.is_some() && interval.is_some() { break; }
  }
  let ms = interval?.parse::<f64>().ok()?;
  if !ms.is_finite() || ms <= 0.0 || ms >= 2000.0 { return None; }
  Some((chain?, ms))
 }
}
#[derive(Default)]
pub struct FrameWindow { chains: HashMap<String, VecDeque<(Instant, f64)>>, last_publish: Option<Instant> }
fn expire(rows: &mut VecDeque<(Instant, f64)>, now: Instant) {
 while rows.front().is_some_and(|v| now.duration_since(v.0) > Duration::from_secs(1)) { rows.pop_front(); }
}
impl FrameWindow {
 pub fn observe(&mut self, chain: &str, now: Instant, ms: f64) -> Option<f64> {
  self.push(chain, now, ms);
  if self.last_publish.is_some_and(|last| now.duration_since(last) < Duration::from_millis(200)) { return None; }
  // ETW delivers batches: the first row can arrive after the old window expires.
  // Keep the update due until enough rows from that batch have arrived.
  let value = self.fps(now)?;
  self.last_publish = Some(now);
  Some(value)
 }
 pub fn push(&mut self, chain: &str, now: Instant, ms: f64) {
  if let Some(rows) = self.chains.get_mut(chain) { expire(rows, now); rows.push_back((now, ms)); }
  else { let mut rows = VecDeque::new(); rows.push_back((now, ms)); self.chains.insert(chain.to_owned(), rows); }
 }
 pub fn fps(&mut self, now: Instant) -> Option<f64> {
  // Called only when publishing, rather than scanning all chains for every frame.
  for rows in self.chains.values_mut() { expire(rows, now); }
  self.chains.retain(|_, rows| !rows.is_empty());
  let rows = self.chains.values().max_by_key(|v| v.len()).filter(|v| v.len() >= 2)?;
  let sum: f64 = rows.iter().map(|v| v.1).sum();
  Some(1000.0 * rows.len() as f64 / sum)
 }
}
#[derive(Default)]
pub struct ForegroundTarget { candidate: u32, since: Option<Instant> }
impl ForegroundTarget {
 pub fn observe(&mut self, pid: u32, own: u32, target: u32, now: Instant) -> Option<u32> {
  if pid == 0 || pid == own || pid == target { self.candidate = 0; self.since = None; return None; }
  if self.candidate != pid { self.candidate = pid; self.since = Some(now); return None; }
  if self.since.is_some_and(|t| now.duration_since(t) >= Duration::from_millis(600)) {
   self.candidate = 0; self.since = None; return Some(pid);
  }
  None
 }
}
pub fn retry_delay(failures: u32) -> Duration { Duration::from_secs((5u64 << failures.saturating_sub(1).min(4)).min(60)) }

#[cfg(test)] mod tests {
 use super::*;
 #[test] fn quoted_csv_and_invalid_intervals() {
  let c = Columns::detect("Application,SwapChainAddress,Note,msBetweenPresents,End").unwrap();
  assert_eq!(c.values("\"game,name.exe\",0x123,\"escaped \"\"quote,comma\"\"\",16.0,last"), Some(("0x123", 16.0)));
  assert!(c.values("game,0x123,short").is_none());
  for invalid in ["NaN", "inf", "0", "-1", "2000", ""] { assert!(c.values(&format!("game,0x123,note,{invalid},last")).is_none()); }
  let reversed = Columns::detect("msBetweenPresents,SwapChainAddress").unwrap();
  assert_eq!(reversed.values("8,0x456"), Some(("0x456", 8.0)));
  assert_eq!(Fields::new("\"a,b\",c,").collect::<Vec<_>>(), vec!["\"a,b\"", "c", ""]);
 }
 #[test] fn one_second_busiest_chain_and_expiration() {
  let now = Instant::now(); let mut window = FrameWindow::default();
  window.push("main", now, 10.0); window.push("main", now + Duration::from_millis(10), 20.0);
  window.push("secondary", now, 100.0);
  assert_eq!(window.fps(now + Duration::from_millis(20)), Some(2000.0 / 30.0));
  // A sample exactly one second old remains, as in the original FPS calculation.
  assert_eq!(window.fps(now + Duration::from_secs(1)), Some(2000.0 / 30.0));
  assert_eq!(window.fps(now + Duration::from_millis(1001)), None);
  window.push("main", now + Duration::from_millis(1010), 5.0);
  assert_eq!(window.chains.len(), 1);
  assert_eq!(window.fps(now + Duration::from_millis(1010)), Some(2000.0 / 25.0));
  assert_eq!(window.fps(now + Duration::from_millis(2011)), None);
  assert!(window.chains.is_empty());
 }
 #[test] fn transient_foreground_and_own_app_do_not_restart() {
  let now = Instant::now(); let mut focus = ForegroundTarget::default();
  assert_eq!(focus.observe(20, 1, 10, now), None);
  assert_eq!(focus.observe(30, 1, 10, now + Duration::from_millis(200)), None);
  assert_eq!(focus.observe(10, 1, 10, now + Duration::from_millis(400)), None);
  assert_eq!(focus.observe(20, 1, 10, now + Duration::from_millis(600)), None);
  assert_eq!(focus.observe(1, 1, 10, now + Duration::from_millis(1000)), None);
  assert_eq!(focus.observe(20, 1, 10, now + Duration::from_millis(1200)), None);
  assert_eq!(focus.observe(20, 1, 10, now + Duration::from_millis(1799)), None);
  assert_eq!(focus.observe(20, 1, 10, now + Duration::from_millis(1800)), Some(20));
  assert_eq!(focus.observe(0, 1, 20, now + Duration::from_millis(2000)), None);
 }
 #[test] fn separated_frame_batches_publish_after_the_second_row() {
  let now = Instant::now(); let mut window = FrameWindow::default();
  assert_eq!(window.observe("main", now, 10.0), None);
  assert_eq!(window.observe("main", now, 10.0), Some(100.0));
  assert_eq!(window.observe("main", now, 10.0), None);
  let next = now + Duration::from_millis(2100);
  assert_eq!(window.observe("main", next, 20.0), None);
  assert_eq!(window.observe("main", next, 20.0), Some(50.0));
  assert_eq!(window.observe("main", next, 20.0), None);
 }
 #[test] fn retry_backoff_is_bounded() {
  assert_eq!([1, 2, 3, 4, 5, 100].map(|n| retry_delay(n).as_secs()), [5, 10, 20, 40, 60, 60]);
 }
}
