//! Defines data structures for requests and responses and their
//! `De/Serialize` instances.

use crate::data::{renku_url::RenkuUrl, submission_id::SubmissionId};
use clap::ValueEnum;
use iso8601_timestamp::Timestamp;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fmt};
use tabled::{
    Table,
    builder::Builder,
    grid::records::vec_records::Cell,
    settings::{Settings, Style, Width, object::Columns},
};

#[derive(Debug, Serialize, Deserialize)]
pub struct SessionLauncher {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub launcher_type: SessionMode,
    /// The `namespace/slug` of the launcher's project. Not part of
    /// the api response, it is filled in by the cli where known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_slug: Option<String>,
}
impl fmt::Display for SessionLauncher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.name, self.id)
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SessionLogs(pub HashMap<String, String>);

impl fmt::Display for SessionLogs {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (k, v) in &self.0 {
            writeln!(f, "- {}", k)?;
            write!(f, "{}", v)?;
        }
        write!(f, "")
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, Copy, ValueEnum)]
pub enum SessionMode {
    #[serde(rename = "interactive")]
    Interactive,
    #[serde(rename = "non-interactive")]
    NonInteractive,
    #[serde(rename = "app")]
    App,
}

impl fmt::Display for SessionMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.to_query_param())
    }
}

impl SessionMode {
    pub fn to_query_param(&self) -> &str {
        match self {
            SessionMode::Interactive => "interactive",
            SessionMode::NonInteractive => "non-interactive",
            SessionMode::App => "app",
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct SessionStartRequest {
    pub launcher_id: String,
    pub session_type: String,
    pub submission_id: Option<SubmissionId>,
    pub job_args_override: Option<Vec<String>>,
    pub job_command_override: Option<Vec<String>>,
    pub resource_class_id: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disk_storage: Option<u32>,
}
impl fmt::Display for SessionStartRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "SessionStart(launcher={}, session_type={}, submission_id={:?}, job_args_overrides={:?}, command={:?}, resource_class_id={:?}, disk_storage={:?})",
            self.launcher_id,
            self.session_type,
            self.submission_id,
            self.job_args_override,
            self.job_command_override,
            self.resource_class_id,
            self.disk_storage
        )
    }
}
#[derive(Debug, Serialize, Deserialize)]
pub struct LauncherList(pub Vec<SessionLauncher>);
impl LauncherList {
    pub fn filter<F>(self, f: F) -> LauncherList
    where
        F: Fn(&SessionLauncher) -> bool,
    {
        let l: Vec<SessionLauncher> = self.0.into_iter().filter(|v| f(v)).collect();
        LauncherList(l)
    }

    pub fn retain<F>(&mut self, f: F)
    where
        F: Fn(&SessionLauncher) -> bool,
    {
        self.0.retain(|v| f(v));
    }

    /// Moves launchers matching the predicate to the front, keeping
    /// the relative order within both groups.
    pub fn sort_first<F>(&mut self, f: F)
    where
        F: Fn(&SessionLauncher) -> bool,
    {
        self.0.sort_by_key(|v| !f(v));
    }
}
/// The minimum width wrapped columns are shrunk to.
const MIN_WRAP_WIDTH: usize = 20;

/// Builds the table and, if writing to a terminal, wraps it to fit
/// the terminal width. Columns whose header is in `no_wrap` are never
/// wrapped (e.g. ids that need to be copied).
fn finish_table(builder: Builder, no_wrap: &[&str]) -> Table {
    let mut table = builder.build();
    table.with(Settings::default().with(Style::sharp()));
    let no_wrap = column_indices(&table, no_wrap);
    if let Some((terminal_size::Width(width), _)) = terminal_size::terminal_size() {
        fit_table(&mut table, width.into(), &no_wrap);
    }
    table
}

/// Returns the indices of the columns with the given headers (the
/// first row of the table).
fn column_indices(table: &Table, headers: &[&str]) -> Vec<usize> {
    let header_row = table.get_records().first();
    headers
        .iter()
        .filter_map(|name| {
            let index = header_row.and_then(|row| row.iter().position(|c| c.text() == *name));
            debug_assert!(index.is_some(), "unknown table column: {}", name);
            index
        })
        .collect()
}

/// Wraps the columns not in `no_wrap` so that the table is at most
/// `max_width` wide. The widest columns are shrunk first, but not
/// below `MIN_WRAP_WIDTH`, so the table may still exceed `max_width`.
fn fit_table(table: &mut Table, max_width: usize, no_wrap: &[usize]) {
    let total = table.total_width();
    if total <= max_width {
        return;
    }
    let mut widths = vec![0; table.count_columns()];
    for row in table.get_records().iter() {
        for (i, cell) in row.iter().enumerate() {
            widths[i] = widths[i].max(cell.width());
        }
    }
    let wrappable: Vec<usize> = (0..widths.len()).filter(|i| !no_wrap.contains(i)).collect();
    let wrapped_width =
        |cap: usize| -> usize { wrappable.iter().map(|&i| widths[i].min(cap)).sum() };

    // The content of the wrappable columns must shrink by the excess
    // width; find the largest column width that achieves this.
    let budget = wrapped_width(usize::MAX).saturating_sub(total - max_width);
    let mut cap = wrappable.iter().map(|&i| widths[i]).max().unwrap_or(0);
    while cap > MIN_WRAP_WIDTH && wrapped_width(cap) > budget {
        cap -= 1;
    }
    for &i in wrappable.iter().filter(|&&i| widths[i] > cap) {
        table.modify(Columns::one(i), Width::wrap(cap).keep_words(true));
    }
}

fn create_launcher_table<'a, I>(data: I) -> Table
where
    I: IntoIterator<Item = &'a SessionLauncher>,
{
    let mut builder = Builder::default();
    for r in data {
        let launcher_type = r.launcher_type.to_string();
        let data = vec![
            r.name.as_str(),
            r.id.as_str(),
            &launcher_type,
            r.project_slug.as_deref().unwrap_or_default(),
            r.project_id.as_str(),
        ];
        builder.push_record(data);
    }
    builder.insert_record(0, vec!["Launcher", "Id", "Type", "Project", "Project Id"]);

    finish_table(builder, &["Id", "Type", "Project Id"])
}

impl fmt::Display for LauncherList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            write!(f, "No launchers found.")
        } else {
            let table = create_launcher_table(&self.0);
            write!(f, "{}", table)
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SessionList(pub Vec<SessionStartResponse>);
impl SessionList {
    pub fn filter<F>(self, f: F) -> SessionList
    where
        F: Fn(&SessionStartResponse) -> bool,
    {
        let l: Vec<SessionStartResponse> = self.0.into_iter().filter(|v| f(v)).collect();
        SessionList(l)
    }

    pub fn retain<F>(&mut self, f: F)
    where
        F: Fn(&SessionStartResponse) -> bool,
    {
        self.0.retain(|v| f(v));
    }
}

fn create_session_table<'a, I>(data: I) -> Table
where
    I: IntoIterator<Item = &'a SessionStartResponse>,
{
    let mut builder = Builder::default();
    for r in data {
        let sub_id = r.submission_id.as_deref().unwrap_or("-");
        let started = r.started.format();
        let status = r.status.state.to_str();
        let storage = r.storage().map_or("-".to_string(), |s| format!("{} GB", s));
        let data = vec![&r.name, sub_id, &r.project_id, status, &started, &storage];
        builder.push_record(data);
    }
    builder.insert_record(
        0,
        vec![
            "Job",
            "Submission Id",
            "Project Id",
            "Status",
            "Started",
            "Storage",
        ],
    );

    finish_table(
        builder,
        &[
            "Job",
            "Submission Id",
            "Project Id",
            "Status",
            "Started",
            "Storage",
        ],
    )
}

impl fmt::Display for SessionList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            write!(f, "No sessions found.")
        } else {
            let table = create_session_table(&self.0);
            write!(f, "{}", table)
        }
    }
}

// New Type to distinguish formatting for job lists and interactive session lists
#[derive(Debug, Serialize, Deserialize)]
pub struct InteractiveSessionList(pub SessionList);

fn create_interactive_session_table<'a, I>(data: I) -> Table
where
    I: IntoIterator<Item = &'a SessionStartResponse>,
{
    let mut builder = Builder::default();
    for r in data {
        let started = r.started.format();
        let status = r.status.state.to_str();
        let url = r.effective_url();
        let data = vec![&r.name, &r.project_id, status, &started, &url];
        builder.push_record(data);
    }
    builder.insert_record(0, vec!["Name", "Project Id", "Status", "Started", "Url"]);

    finish_table(builder, &["Name", "Project Id", "Status", "Started", "Url"])
}

impl fmt::Display for InteractiveSessionList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.0.is_empty() {
            write!(f, "No sessions found.")
        } else {
            let table = create_interactive_session_table(&self.0.0);
            write!(f, "{}", table)
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionState {
    Running,
    Starting,
    Stopping,
    Failed,
    Hibernated,
    Succeeded,
}

impl SessionState {
    pub fn is_running(&self) -> bool {
        match self {
            SessionState::Running => true,
            SessionState::Starting => true,
            SessionState::Stopping => true,
            SessionState::Failed => false,
            SessionState::Hibernated => false,
            SessionState::Succeeded => false,
        }
    }
    pub fn to_str(&self) -> &'static str {
        match self {
            SessionState::Failed => "Failed",
            SessionState::Hibernated => "Hibernated",
            SessionState::Running => "Running",
            SessionState::Starting => "Starting",
            SessionState::Stopping => "Stopping",
            SessionState::Succeeded => "Succeeded",
        }
    }
}

impl fmt::Display for SessionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.to_str())
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SessionStatus {
    pub message: Option<String>,
    pub state: SessionState,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SessionResources {
    pub requests: Option<SessionResourcesRequests>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SessionResourcesRequests {
    /// Disk storage in gigabytes
    pub storage: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SessionStartResponse {
    pub image: String,
    pub name: String,
    pub project_id: String,
    pub launcher_id: String,
    pub submission_id: Option<String>,
    pub status: SessionStatus,
    pub started: Timestamp,
    pub session_type: SessionMode,
    pub url: String,
    pub external_url: Option<String>,
    #[serde(default)]
    pub resources: Option<SessionResources>,
}
impl SessionStartResponse {
    /// The disk storage of the session in gigabytes, if reported.
    pub fn storage(&self) -> Option<u32> {
        self.resources
            .as_ref()
            .and_then(|r| r.requests.as_ref())
            .and_then(|r| r.storage)
    }
}
impl SessionStartResponse {
    pub fn effective_url(&self) -> String {
        match &self.external_url {
            Some(u) => u.clone(),
            None => self.url.clone(),
        }
    }
}

impl fmt::Display for SessionStartResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let table = match self.session_type {
            SessionMode::Interactive => create_interactive_session_table(vec![self]),
            SessionMode::NonInteractive => create_session_table(vec![self]),
            SessionMode::App => create_interactive_session_table(vec![self]),
        };
        write!(f, "{}", table)
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub enum Visibility {
    #[serde(alias = "public")]
    Public,
    #[serde(alias = "private")]
    Private,
}
impl fmt::Display for Visibility {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}",
            match self {
                Visibility::Private => "private",
                Visibility::Public => "public",
            }
        )
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SearchServiceVersion {
    pub name: String,
    pub version: String,
    #[serde(alias = "headCommit")]
    pub head_commit: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SimpleVersion {
    pub version: String,
}

/// Describes the version information provided by the renku platform.
#[derive(Debug, Serialize, Deserialize)]
pub struct VersionInfo {
    pub renku_url: RenkuUrl,
    pub renku: SimpleVersion,
}

impl fmt::Display for VersionInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Renku Platform:\nUrl: {}\nVersion: {}",
            self.renku_url, self.renku.version
        )
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ResourceClass {
    pub id: i64,
    pub name: String,
    pub cpu: f64,
    pub memory: u64,
    pub gpu: u64,
    #[serde(default)]
    pub default: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ResourcePool {
    pub id: i64,
    pub name: String,
    #[serde(default)]
    pub classes: Vec<ResourceClass>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ResourceClassList(pub Vec<ResourceClass>);
impl ResourceClassList {
    pub fn filter<F>(self, f: F) -> ResourceClassList
    where
        F: Fn(&ResourceClass) -> bool,
    {
        let l: Vec<ResourceClass> = self.0.into_iter().filter(|v| f(v)).collect();
        ResourceClassList(l)
    }

    pub fn retain<F>(&mut self, f: F)
    where
        F: Fn(&ResourceClass) -> bool,
    {
        self.0.retain(|v| f(v));
    }
}

fn create_resource_class_table<'a, I>(data: I) -> Table
where
    I: IntoIterator<Item = &'a ResourceClass>,
{
    let mut builder = Builder::default();
    for r in data {
        let id = r.id.to_string();
        let cpu = r.cpu.to_string();
        let memory = r.memory.to_string();
        let gpu = r.gpu.to_string();
        let default = if r.default { "yes" } else { "" };
        let data = vec![&r.name, &id, &cpu, &memory, &gpu, default];
        builder.push_record(data);
    }
    builder.insert_record(
        0,
        vec![
            "Resource Class",
            "Id",
            "CPU",
            "Memory (GB)",
            "GPU",
            "Default",
        ],
    );

    finish_table(builder, &["Id", "CPU", "Memory (GB)", "GPU", "Default"])
}

impl fmt::Display for ResourceClassList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            write!(f, "No resource classes found.")
        } else {
            let table = create_resource_class_table(&self.0);
            write!(f, "{}", table)
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct NamespaceDetails {
    pub id: String,
    pub name: String,
    pub slug: String,
    pub path: String,
}
impl fmt::Display for NamespaceDetails {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Namespace: {} ({})", self.path, self.id)
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProjectDetails {
    pub id: String,
    pub name: String,
    pub namespace: String,
    pub slug: String,
    pub visibility: Visibility,
    pub etag: Option<String>,
    pub repositories: Vec<String>,
    pub description: Option<String>,
    pub keywords: Vec<String>,
    pub creation_date: Timestamp,
}
impl ProjectDetails {
    /// The project's `namespace/slug`.
    pub fn full_slug(&self) -> String {
        format!("{}/{}", self.namespace, self.slug)
    }
}
impl fmt::Display for ProjectDetails {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let lines = self
            .repositories
            .iter()
            .fold(String::new(), |a, b| a + "\n  - " + b);
        write!(
            f,
            "Id: {}\nNamespace/Slug: {}/{}\nVisibility: {}\nCreated At: {}\nRepositories:{}",
            self.id, self.namespace, self.slug, self.visibility, self.creation_date, lines
        )
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ProjectList(pub Vec<ProjectDetails>);
impl ProjectList {
    pub fn filter<F>(self, f: F) -> ProjectList
    where
        F: Fn(&ProjectDetails) -> bool,
    {
        let l: Vec<ProjectDetails> = self.0.into_iter().filter(|v| f(v)).collect();
        ProjectList(l)
    }

    pub fn retain<F>(&mut self, f: F)
    where
        F: Fn(&ProjectDetails) -> bool,
    {
        self.0.retain(|v| f(v));
    }
}

fn create_project_table<'a, I>(data: I) -> Table
where
    I: IntoIterator<Item = &'a ProjectDetails>,
{
    let mut builder = Builder::default();
    for r in data {
        let identifier = r.full_slug();
        let data = vec![&r.name, &identifier, r.id.as_str()];
        builder.push_record(data);
    }
    builder.insert_record(0, vec!["Project", "Identifier", "Id"]);

    finish_table(builder, &["Identifier", "Id"])
}

impl fmt::Display for ProjectList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            write!(f, "No projects found.")
        } else {
            let table = create_project_table(&self.0);
            write!(f, "{}", table)
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct RenkuError {
    pub code: i32,
    pub message: String,
}

impl fmt::Display for RenkuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Error: {} - {}", self.code, self.message)
    }
}

/// Error response can be either a concrete renku error, or an error
/// from the proxy/gateway then there is only a message field.
#[derive(Debug, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub error: Option<RenkuError>,
    pub message: Option<String>,
}

impl ErrorResponse {
    pub fn code(&self) -> Option<i32> {
        self.error.as_ref().map(|em| em.code)
    }
}

impl fmt::Display for ErrorResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.error {
            Some(re) => write!(f, "{}", re),
            None => {
                if let Some(m) = &self.message {
                    write!(f, "{}", m)
                } else {
                    write!(f, "No error message.")
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launcher(id: &str, project_id: &str) -> SessionLauncher {
        SessionLauncher {
            id: id.into(),
            project_id: project_id.into(),
            name: id.into(),
            launcher_type: SessionMode::Interactive,
            project_slug: None,
        }
    }

    #[test]
    fn sort_first_moves_matches_to_front_and_keeps_order() {
        let mut list = LauncherList(vec![
            launcher("a", "other1"),
            launcher("b", "own1"),
            launcher("c", "other2"),
            launcher("d", "own2"),
            launcher("e", "own1"),
        ]);
        let own = ["own1", "own2"];
        list.sort_first(|l| own.contains(&l.project_id.as_str()));
        let ids: Vec<&str> = list.0.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, vec!["b", "d", "e", "a", "c"]);
    }

    #[test]
    fn launcher_without_project_slug_deserializes() {
        let json = r#"{"id": "01J0", "project_id": "01P0", "name": "Jupyter",
            "launcher_type": "interactive", "resource_class_id": 1}"#;
        let l: SessionLauncher = serde_json::from_str(json).unwrap();
        assert_eq!(l.project_slug, None);
        assert!(!serde_json::to_string(&l).unwrap().contains("project_slug"));
    }

    fn sample_table() -> Table {
        let mut builder = Builder::default();
        builder.push_record(["Name", "Id"]);
        builder.push_record([
            "A rather long launcher name that needs wrapping",
            "01JAZ2BJQRXR605AH7ZPMTN8KJ",
        ]);
        builder.push_record(["Short", "01JB1E63JAF98CHQ568YYMHHA0"]);
        let mut table = builder.build();
        table.with(Style::sharp());
        table
    }

    #[test]
    fn fit_table_wraps_to_width_and_keeps_no_wrap_columns() {
        let mut table = sample_table();
        assert!(table.total_width() > 60);
        fit_table(&mut table, 60, &[1]);
        assert!(table.total_width() <= 60, "{}", table);
        let out = table.to_string();
        assert!(out.contains("01JAZ2BJQRXR605AH7ZPMTN8KJ"), "{}", out);
        assert!(out.contains("01JB1E63JAF98CHQ568YYMHHA0"), "{}", out);
        assert!(!out.contains("A rather long launcher name that needs wrapping"));
    }

    #[test]
    fn fit_table_leaves_narrow_tables_alone() {
        let mut table = sample_table();
        let before = table.to_string();
        fit_table(&mut table, 200, &[1]);
        assert_eq!(table.to_string(), before);
    }

    #[test]
    fn fit_table_does_not_shrink_below_minimum() {
        let mut table = sample_table();
        fit_table(&mut table, 20, &[1]);
        let out = table.to_string();
        assert!(out.contains("01JAZ2BJQRXR605AH7ZPMTN8KJ"), "{}", out);
        assert!(out.lines().all(|l| l.chars().count() >= MIN_WRAP_WIDTH));
    }

    #[test]
    fn column_indices_finds_headers() {
        let table = sample_table();
        assert_eq!(column_indices(&table, &["Id"]), vec![1]);
        assert_eq!(column_indices(&table, &["Id", "Name"]), vec![1, 0]);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "unknown table column: Nope")]
    fn column_indices_panics_on_unknown_header_in_debug() {
        column_indices(&sample_table(), &["Nope"]);
    }

    #[test]
    fn tables_only_use_existing_no_wrap_columns() {
        // column_indices panics on unknown headers in debug builds
        create_launcher_table(&[]);
        create_session_table(&[]);
        create_interactive_session_table(&[]);
        create_resource_class_table(&[]);
        create_project_table(&[]);
    }
}
