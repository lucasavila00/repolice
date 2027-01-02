//! The pages of the web app and their actions: the types, who can ask, and the handlers. `packages/repolice-web` draws them.
//!
//! `./contract.sh` writes the types and the paths for the browser.

use std::sync::Arc;

use aula_inertia::{
    App, Fault, Let, Lets, Params, Props, Reply, Request, action_handler, away, failure,
    page_handler, page_here, redirect,
};
use axum::extract;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::response::{IntoResponse as _, Response};
use axum::routing::{MethodRouter, any};
use chrono::{DateTime, Utc};
use job_queue::view::{self, Filter, State};
use job_queue_board::{Board, Job, Look};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use url::{Url, form_urlencoded};

use self::routes::Handlers;
use crate::activity::{self, CallFind, Calls, LastPush};
use crate::answer::Failure;
use crate::checks::{self, CheckOf, PackageLook};
use crate::paths::MCP;
use crate::reports::{self, Find, Finding, List, Of, Sum};
use crate::server::Server;
use crate::session;
use crate::sign_in::{Person, Renewed};

/// Who can ask.
mod who {
    /// A person who signed in. Each other one gets the page with **Sign in**.
    pub struct SignedIn;
}

#[derive(Clone, Copy)]
pub enum Who {
    SignedIn,
}

impl Who {
    const fn needs_no_sign_in(&self) -> bool {
        match self {
            Self::SignedIn => false,
        }
    }
}

#[allow(dead_code, reason = "the macro makes more than a small app uses")]
mod routes {
    use super::{
        ActivityProps, CallFind, ConnectProps, Find, HomeProps, JobPath, JobProps, Look, Of,
        OverviewProps, PackageFind, PackageProps, PauseQueue, QueueProps, ReportProps,
        ReportsProps, SignOut, Who, who,
    };

    aula_inertia::routes! {
        scope who: SignedIn, cache: Nobody {
            page "/queue" => QUEUE(query: Look) -> QueueProps;
            page "/jobs/{id}" => JOB(path: JobPath) -> JobProps;
            page "/" => HOME() -> HomeProps;
            page "/overview" => OVERVIEW(query: Of) -> OverviewProps;
            page "/package" => PACKAGE(query: PackageFind) -> PackageProps;
            page "/reports" => REPORTS(query: Find) -> ReportsProps;
            page "/reports/{id}" => REPORT(path: JobPath) -> ReportProps;
            page "/activity" => ACTIVITY(query: CallFind) -> ActivityProps;
            page "/connect" => CONNECT(query: Of) -> ConnectProps;
            action "/actions/queue/pause" => PAUSE(body: PauseQueue);
            action "/actions/sign-out" => SIGN_OUT(body: SignOut);
        }
    }
}

/// The number of a job or of a report.
#[derive(Deserialize, Serialize, TS)]
pub struct JobPath {
    id: i64,
}

/// A repository in the list.
#[derive(Serialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct Repository {
    name: String,
    /// If a person stopped its queue.
    is_paused: bool,
    /// The checks that wait for a suspect look. Each look is a task that an AI gets when it asks.
    need_look: usize,
    /// The tasks that have no end.
    #[ts(type = "number")]
    open_tasks: i64,
}

/// The query string of the page of a package.
#[derive(Deserialize, Serialize, TS)]
pub struct PackageFind {
    repository: String,
    package: String,
}

/// Stops or starts a queue. It is the only control of a person: ADR 1.
#[derive(Deserialize, TS)]
pub struct PauseQueue {
    queue: String,
    stop: bool,
}

#[derive(Deserialize, TS)]
#[ts(type = "Record<string, never>")]
pub struct SignOut {}

/// The page component and its props.
macro_rules! components {
    ($($name:literal: $(#[$docs:meta])* $props:ident { $($(#[$of:meta])* $field:ident: $type:ty,)* })*) => {
        $(
            $(#[$docs])*
            #[derive(Serialize, TS)]
            #[serde(rename_all = "camelCase")]
            pub struct $props { $($(#[$of])* pub $field: $type,)* }

            impl Props for $props {
                const COMPONENT: &str = $name;
            }
        )*

        #[cfg(test)]
        fn declare_components(table: &mut aula_inertia::typescript::Declaration) {
            $(table.line::<$props>($name);)*
        }
    };
}

components! {
    "Home": HomeProps { email: String, list: Vec<Repository>, sums: Vec<Sum>, }
    "Queue":
        /// `need_look`: the checks that wait for a suspect look. They have no job.
        QueueProps { email: String, repositories: Vec<String>, need_look: usize, board: Board, look: Look, }
    "Job": JobProps { email: String, repositories: Vec<String>, job: Job, }
    "Overview":
        /// `checks`: each rule and package, and where it is in each stage.
        OverviewProps { email: String, repositories: Vec<String>, checks: Vec<CheckOf>, last_push: Option<LastPush>, sums: Vec<Sum>, of: Of, }
    "Package":
        /// `looks`: one for each rule. `sums`: the reports of the package, also the archived ones. `now`: the time of the answer.
        PackageProps { email: String, repositories: Vec<String>, #[ts(type = "string")] now: DateTime<Utc>, looks: Vec<PackageLook>, sums: Vec<Sum>, of: PackageFind, }
    "Reports": ReportsProps { email: String, repositories: Vec<String>, list: List, find: Find, }
    "Report": ReportProps { email: String, repositories: Vec<String>, report: Finding, }
    "Activity": ActivityProps { email: String, repositories: Vec<String>, calls: Calls, find: CallFind, }
    "Connect": ConnectProps { email: String, repositories: Vec<String>, mcp: String, of: Of, }
    "Welcome": WelcomeProps { sign_in: String, }
    "Error": ErrorProps { status: u16, message: String, }
    "Authorize":
        /// What a client asks of the person. `local`: the client is on the computer of the person.
        AuthorizeProps { client: String, redirect_host: String, local: bool, handle: String, }
}

/// The state of the handlers.
#[derive(Clone)]
pub struct WebApp(pub Arc<Server>);

impl App for WebApp {
    type Error = ErrorProps;

    fn version(&self) -> &str {
        &self.0.web_app.version
    }

    fn url(&self) -> &Url {
        &self.0.config.app_url.root
    }

    fn document(&self, page: &str) -> String {
        self.0.web_app.document.replace("<!--page-->", page)
    }

    fn fault(&self, fault: Fault) -> (StatusCode, String) {
        Failure(fault).told()
    }

    async fn error(&self, _: &Request, status: StatusCode, message: String) -> ErrorProps {
        ErrorProps { status: status.as_u16(), message }
    }
}

impl Lets<who::SignedIn> for WebApp {
    type Asker = Person;

    async fn let_in(
        &self,
        _: &who::SignedIn,
        request: &Request,
        _: &Params,
    ) -> Result<Let<Person>, Reply> {
        match self.0.person(&request.headers).await? {
            Renewed::Signed(person) => Ok(Let::new(person)),
            Renewed::Ended => {
                let mut query = form_urlencoded::Serializer::new(String::new());
                let sign_in =
                    format!("/login?{}", query.append_pair("next", &request.page()).finish());
                Err(match request.method {
                    Method::POST => away(sign_in, HeaderMap::new()),
                    _ => page_here(request, &WelcomeProps { sign_in }, HeaderMap::new()),
                })
            }
            Renewed::Unavailable => {
                Err(failure(StatusCode::SERVICE_UNAVAILABLE, self.0.try_again().to_string()))
            }
        }
    }
}

/// The answer of each path that is not one of the router: a page, an action, or the page of an error.
pub fn answer(server: &Arc<Server>) -> MethodRouter<Arc<Server>> {
    let handlers = Handlers::<WebApp> {
        HOME: page_handler(home),
        QUEUE: page_handler(queue),
        JOB: page_handler(job),
        OVERVIEW: page_handler(overview),
        PACKAGE: page_handler(package),
        REPORTS: page_handler(reports),
        REPORT: page_handler(report),
        ACTIVITY: page_handler(activity),
        CONNECT: page_handler(connect),
        PAUSE: action_handler(pause),
        SIGN_OUT: action_handler(session::sign_out),
    };
    let (app, table) = (WebApp(server.clone()), Arc::new(handlers.table()));
    any(move |request: extract::Request| async move {
        let (parts, body) = request.into_parts();
        let asked = Request::new(&app, &parts);
        let found = table.fetch(&app, extract::Request::from_parts(parts, body)).await?;
        let mut answer: Response = match found {
            Some(answer) => answer.into_response(),
            None => {
                let reply = failure(StatusCode::NOT_FOUND, "There is no such page.");
                aula_inertia::answer(&app, &asked, reply).await?
            }
        };
        let keeps = HeaderValue::from_static("private, no-store");
        answer.headers_mut().insert(header::CACHE_CONTROL, keeps);
        Ok::<_, Failure>(answer)
    })
}

/// The names of the repositories: each one has its own queue.
async fn repositories(server: &Server) -> Result<Vec<String>, Reply> {
    Ok(checks::repositories(&server.database).await?)
}

/// A page is of one repository. With none, the person chooses one on the home.
fn need(repository: Option<&String>) -> Result<(), Reply> {
    if repository.is_some_and(|name| !name.is_empty()) { Ok(()) } else { Err(redirect("/")) }
}

/// `/`: the repositories. With only one, it opens this one.
async fn home(
    WebApp(server): WebApp,
    person: Person,
    _: Request,
    (): (),
    (): (),
) -> Result<HomeProps, Reply> {
    let db = &mut *server.database.acquire().await?;
    let all = checks::repositories(&server.database).await?;
    if let [one] = &all[..] {
        let mut query = form_urlencoded::Serializer::new(String::new());
        let query = query.append_pair("repository", one).finish();
        return Err(redirect(format!("/overview?{query}")));
    }
    let mut list = Vec::new();
    for name in all {
        let need_look = checks::waiting_looks(&server.database, &name).await?;
        let is_paused = job_queue::is_paused(db, &name).await?;
        let filter = Filter { queue: Some(name.clone()), ..Filter::default() };
        let counts = view::counts(db, &filter).await?;
        let is_open = |state: State| !matches!(state, State::Completed | State::Failed);
        let open_tasks =
            counts.iter().filter(|(state, _)| is_open(*state)).map(|(_, count)| count).sum();
        list.push(Repository { name, is_paused, need_look, open_tasks });
    }
    let sums = reports::sums(&server.database, None, None, false).await?;
    Ok(HomeProps { email: person.email, list, sums })
}

/// `/queue`: the queue.
async fn queue(
    WebApp(server): WebApp,
    person: Person,
    _: Request,
    (): (),
    look: Look,
) -> Result<QueueProps, Reply> {
    need(look.queue.as_ref())?;
    let queue = look.queue.as_deref().unwrap_or_default();
    let need_look = checks::waiting_looks(&server.database, queue).await?;
    let repositories = repositories(&server).await?;
    let board = job_queue_board::board(&mut *server.database.acquire().await?, &look).await?;
    Ok(QueueProps { email: person.email, repositories, need_look, board, look })
}

/// `/jobs/<number>`: a job of the queue.
async fn job(
    WebApp(server): WebApp,
    person: Person,
    _: Request,
    JobPath { id }: JobPath,
    (): (),
) -> Result<JobProps, Reply> {
    let job = job_queue_board::job(&mut *server.database.acquire().await?, id).await?;
    let job = job.ok_or_else(|| failure(StatusCode::NOT_FOUND, "No job has this number."))?;
    Ok(JobProps { email: person.email, repositories: repositories(&server).await?, job })
}

/// `/overview`: what to correct, where the work is, where the reports are, and how many were right.
async fn overview(
    WebApp(server): WebApp,
    person: Person,
    _: Request,
    (): (),
    of: Of,
) -> Result<OverviewProps, Reply> {
    need(of.repository.as_ref())?;
    let checks =
        checks::all(&server.database, of.repository.as_deref().unwrap_or_default()).await?;
    let repositories = repositories(&server).await?;
    let sums = reports::sums(&server.database, of.repository.as_ref(), None, false).await?;
    let last_push = activity::last_push(&server.database, of.repository.as_ref()).await?;
    Ok(OverviewProps { email: person.email, repositories, checks, last_push, sums, of })
}

/// `/package`: when each rule looked at a package, and how many reports there are. The reports are in the list.
async fn package(
    WebApp(server): WebApp,
    person: Person,
    _: Request,
    (): (),
    of: PackageFind,
) -> Result<PackageProps, Reply> {
    let looks = checks::of_package(&server.database, &of.repository, &of.package).await?;
    let mut sums = reports::sums(&server.database, Some(&of.repository), None, true).await?;
    sums.retain(|sum| sum.package == of.package);
    if looks.is_empty() && sums.is_empty() {
        return Err(failure(StatusCode::NOT_FOUND, "repolice has no package with this name."));
    }
    let repositories = repositories(&server).await?;
    Ok(PackageProps { email: person.email, repositories, now: Utc::now(), looks, sums, of })
}

/// `/reports`: the list of the reports.
async fn reports(
    WebApp(server): WebApp,
    person: Person,
    _: Request,
    (): (),
    find: Find,
) -> Result<ReportsProps, Reply> {
    need(find.repository.as_ref())?;
    let repositories = repositories(&server).await?;
    let list = reports::list(&server.database, &find).await?;
    Ok(ReportsProps { email: person.email, repositories, list, find })
}

/// `/reports/<number>`: one report.
async fn report(
    WebApp(server): WebApp,
    person: Person,
    _: Request,
    JobPath { id }: JobPath,
    (): (),
) -> Result<ReportProps, Reply> {
    let report = reports::finding(&server.database, id).await?;
    let report =
        report.ok_or_else(|| failure(StatusCode::NOT_FOUND, "No report has this number."))?;
    Ok(ReportProps { email: person.email, repositories: repositories(&server).await?, report })
}

/// `/activity`: the calls of all the repositories, because a call can have none.
async fn activity(
    WebApp(server): WebApp,
    person: Person,
    _: Request,
    (): (),
    find: CallFind,
) -> Result<ActivityProps, Reply> {
    let calls = activity::calls(&server.database, &find).await?;
    Ok(ActivityProps {
        email: person.email,
        repositories: repositories(&server).await?,
        calls,
        find,
    })
}

/// `/connect`: how an AI uses the queue. It needs no repository: the first one comes from here too.
async fn connect(
    WebApp(server): WebApp,
    person: Person,
    _: Request,
    (): (),
    of: Of,
) -> Result<ConnectProps, Reply> {
    let mcp = format!("{}{MCP}", server.config.app_url.url);
    Ok(ConnectProps { email: person.email, repositories: repositories(&server).await?, mcp, of })
}

/// Stops or starts a queue, and shows the page of the person again.
async fn pause(
    WebApp(server): WebApp,
    _: Person,
    request: Request,
    PauseQueue { queue, stop }: PauseQueue,
) -> Result<Reply, Reply> {
    let db = &mut *server.database.acquire().await?;
    if stop {
        job_queue::pause_queue(db, &queue).await?;
    } else {
        job_queue::resume_queue(db, &queue).await?;
    }
    Ok(redirect(request.page()))
}

#[cfg(test)]
mod tests {
    use std::{env, fs};

    use aula_inertia::typescript::Declaration;
    use aula_typescript::File;

    use super::declare_components;
    use super::routes::{declare_actions, declare_pages};

    /// The browser has the types of this file. `./contract.sh` writes them.
    #[test]
    fn the_contract_of_the_browser_is_current() {
        let header =
            "Written by ./contract.sh from crates/repolice-server/src/pages.rs. Do not edit.";
        let mut app = Declaration::new(File::new(header));
        app.table("components", declare_components);
        app.table("pages", declare_pages);
        app.table("actions", declare_actions);
        let text = app.text("import parse from \"../generated/parser.js\";\n");
        let path =
            concat!(env!("CARGO_MANIFEST_DIR"), "/../../packages/repolice-web/src/contract.ts");
        if env::var_os("WRITE_CONTRACT").is_some() {
            fs::write(path, &text).unwrap();
        }
        assert!(fs::read_to_string(path).unwrap() == text, "run ./contract.sh");
    }
}
