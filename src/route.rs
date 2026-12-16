//! Application routes (mirrors the React Router table in `src/App.tsx`).

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    Home,
    Posts,
    PostView(String),
    PostEdit(Option<String>),
    PublicAuthor(String),
    Dashboard,
    MyProfile,
    Activity,
    Admin,
    Settings,
    Energy,
    Thermal,
    Explosion,
    Destruction,
    Earthquake,
    Storm,
    Kinetic,
    Gbe,
    BlackHole,
    PixelScaling,
    ImageScaling,
    Volume,
    Mass,
    Speed,
    Force,
    InverseSquare,
    Conversions,
    NotFound,
}

impl Route {
    /// Resolve a path or full URL (including `vs-calc://...` deep links or fragment paths).
    pub fn from_path(path: &str) -> Route {
        let path = path.trim();
        let path_only = if let Some(rest) = path.strip_prefix("vs-calc://") {
            rest.trim_start_matches('/')
        } else {
            path.trim_start_matches('/')
        };
        let path_only = path_only.split(['?', '#']).next().unwrap_or("");
        let mut parts = path_only.split('/').filter(|s| !s.is_empty());
        match (parts.next(), parts.next(), parts.next()) {
            (None, _, _) => Route::Home,
            (Some("pixelscaling"), _, _) => Route::PixelScaling,
            (Some("volume"), _, _) => Route::Volume,
            (Some("mass"), _, _) => Route::Mass,
            (Some("energy"), _, _) => Route::Energy,
            (Some("destruction"), _, _) => Route::Destruction,
            (Some("gbe"), _, _) => Route::Gbe,
            (Some("explosion"), _, _) => Route::Explosion,
            (Some("thermal"), _, _) => Route::Thermal,
            (Some("speed"), _, _) => Route::Speed,
            (Some("kinetic"), _, _) => Route::Kinetic,
            (Some("earthquake"), _, _) => Route::Earthquake,
            (Some("storm"), _, _) => Route::Storm,
            (Some("imagescaling"), _, _) => Route::ImageScaling,
            (Some("inverse-square"), _, _) => Route::InverseSquare,
            (Some("force"), _, _) => Route::Force,
            (Some("black-hole"), _, _) => Route::BlackHole,
            (Some("conversions"), _, _) => Route::Conversions,
            (Some("posts"), Some("new"), _) => Route::PostEdit(None),
            (Some("posts"), Some(id), Some("edit")) => Route::PostEdit(Some(id.to_string())),
            (Some("posts"), Some(id), _) => Route::PostView(id.to_string()),
            (Some("posts"), None, _) => Route::Posts,
            (Some("users"), Some(id), _) => Route::PublicAuthor(id.to_string()),
            (Some("dashboard"), _, _) => Route::Dashboard,
            (Some("profile"), _, _) => Route::MyProfile,
            (Some("activity"), _, _) => Route::Activity,
            (Some("admin"), _, _) => Route::Admin,
            (Some("settings"), _, _) => Route::Settings,
            _ => Route::NotFound,
        }
    }

    pub fn path(&self) -> String {
        match self {
            Route::Home => "/".into(),
            Route::Posts => "/posts".into(),
            Route::PostView(id) => format!("/posts/{id}"),
            Route::PostEdit(None) => "/posts/new".into(),
            Route::PostEdit(Some(id)) => format!("/posts/{id}/edit"),
            Route::PublicAuthor(id) => format!("/users/{id}"),
            Route::Dashboard => "/dashboard".into(),
            Route::MyProfile => "/profile".into(),
            Route::Activity => "/activity".into(),
            Route::Admin => "/admin".into(),
            Route::Settings => "/settings".into(),
            Route::Energy => "/energy".into(),
            Route::Thermal => "/thermal".into(),
            Route::Explosion => "/explosion".into(),
            Route::Destruction => "/destruction".into(),
            Route::Earthquake => "/earthquake".into(),
            Route::Storm => "/storm".into(),
            Route::Kinetic => "/kinetic".into(),
            Route::Gbe => "/gbe".into(),
            Route::BlackHole => "/black-hole".into(),
            Route::PixelScaling => "/pixelscaling".into(),
            Route::ImageScaling => "/imagescaling".into(),
            Route::Volume => "/volume".into(),
            Route::Mass => "/mass".into(),
            Route::Speed => "/speed".into(),
            Route::Force => "/force".into(),
            Route::InverseSquare => "/inverse-square".into(),
            Route::Conversions => "/conversions".into(),
            Route::NotFound => "/404".into(),
        }
    }

    pub fn title(&self) -> &'static str {
        match self {
            Route::Home => "Home",
            Route::Posts => "Posts",
            Route::PostView(_) => "Post",
            Route::PostEdit(_) => "Post Editor",
            Route::PublicAuthor(_) => "Author",
            Route::Dashboard => "Dashboard",
            Route::MyProfile => "My Profile",
            Route::Activity => "Activity",
            Route::Admin => "Admin Panel",
            Route::Settings => "Settings",
            Route::Energy => "Mass, Kinetic & Potential Energy",
            Route::Thermal => "Thermal Energy",
            Route::Explosion => "Explosion Yield",
            Route::Destruction => "Destruction Values",
            Route::Earthquake => "Earthquake",
            Route::Storm => "Storm / Clouds",
            Route::Kinetic => "Meteor Impact",
            Route::Gbe => "GBE",
            Route::BlackHole => "Black Hole",
            Route::PixelScaling => "Pixel Scaling",
            Route::ImageScaling => "Image Scaling",
            Route::Volume => "Volume",
            Route::Mass => "Mass",
            Route::Speed => "Speed",
            Route::Force => "Force",
            Route::InverseSquare => "Inverse Square",
            Route::Conversions => "Conversions",
            Route::NotFound => "Not Found",
        }
    }

    /// Routes that require authentication (`ProtectedRoute` in the web app).
    pub fn requires_auth(&self) -> bool {
        matches!(
            self,
            Route::Dashboard
                | Route::PostEdit(_)
                | Route::MyProfile
                | Route::Activity
                | Route::Admin
        )
    }

    /// Path to highlight in the navigation bar.
    pub fn is_active(&self, path: &str) -> bool {
        match (self, path) {
            (Route::Home, "/") => true,
            (Route::Home, _) => false,
            (_, "/") => false,
            _ => self.path().starts_with(path),
        }
    }
}
