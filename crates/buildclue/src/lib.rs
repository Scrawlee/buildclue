//! Finds how to build a web project from its files: the folder it is in, its
//! framework, the install and build commands, the folder the static site lands
//! in, the Node version it needs, how to start it and how to test it. Nothing
//! is executed.
//!
//! ```
//! use buildclue::{Options, Tree, detect};
//!
//! let mut tree = Tree::new();
//! tree.insert("package.json", r#"{"scripts":{"build":"vite build"},"devDependencies":{"vite":"^8.0.0"}}"#);
//! tree.insert("pnpm-lock.yaml", "lockfileVersion: '9.0'");
//! let site = detect(&tree, &Options::default()).unwrap();
//! assert_eq!(site.framework.id, "vite");
//! assert_eq!(site.build_command.as_deref(), Some("pnpm run build"));
//! assert_eq!(site.output_dir.as_deref(), Some("dist"));
//! ```
//!
//! # Without the whole repository
//!
//! A remote repository costs one listing and a few reads: give every path to
//! [`Tree::from_paths`], ask [`Tree::files_to_read`] which contents matter,
//! [`Tree::insert`] them, then call [`detect`].

mod check;
mod detect;
mod doctor;
mod env;
mod explain;
mod generators;
mod hosting;
mod js;
mod model;
mod node;
mod path;
mod rank;
mod rules;
mod services;
mod shell;
mod text;
mod tree;
mod yaml;

pub use check::{Build, CheckOptions, Problem, ProblemCode, Severity, check};
pub use detect::{detect, detect_all};
pub use doctor::{Finding, FindingCode, Machine, Needs, VersionCommand, diagnose, needs};
pub use explain::{Cause, CauseCode, explain};
pub use model::{
    Confidence, Detection, Dev, EnvVariable, Fix, Framework, HeaderRule, Options, PackageManager,
    PackageManagerName, Redirect, Service, TestKind, TestSuite, Tool, Warning, WarningCode,
};
pub use tree::{FileRequest, Tree};
