//! Command sets and packages installed in the settings, and what they bring.
use super::{Settings, command_sets, paths, read_object, shown, write_object};
use crate::agent_cli::packages::{self, Source};
use scramjet::agent::{Origin, Set, directory_name, sets_in};
use serde_json::json;
use std::path::{Path, PathBuf};

impl Settings {
    /// Installs `directory` by reference: a command set goes in `commandSets`; another directory
    /// holding sets (as a package's clone holds them, `sets_in`), a `skills` or a `themes`
    /// directory goes in `packages`, as Pi installs a local path, and its sets installed in
    /// `commandSets` before move into it. Refused when a set of one's name is installed from
    /// elsewhere. Each is written by its absolute path, with `~` for the home directory so that
    /// the settings serve another machine's home too.
    pub(in crate::agent_cli) fn install_directory(
        &mut self,
        directory: &Path,
    ) -> Result<Installed, String> {
        let directory = std::path::absolute(directory).map_err(|e| e.to_string())?;
        match Set::at(&directory, Origin::Installed) {
            Ok(set) => self.install_set(set).map(Installed::Set),
            Err(why) => self.add_local_package(directory, Some(why)),
        }
    }

    /// Installs the absolute `directory` in `packages`, as `install_directory` installs one
    /// that is not itself a set; `why` says why it is not, when that was asked.
    pub(in crate::agent_cli) fn add_local_package(
        &mut self,
        directory: PathBuf,
        why: Option<String>,
    ) -> Result<Installed, String> {
        let held = sets_in(&directory);
        let (skills, themes) = extras(&directory);
        if held.is_empty() && skills.is_none() && themes.is_none() {
            if let Some(why) = scramjet_1_extension(&directory) {
                return Err(format!("{} {why}", shown(&directory)));
            }
            let why = why.unwrap_or_else(|| format!("{} is no command set", shown(&directory)));
            return Err(match directory.is_dir() {
                true => format!(
                    "{why}, and holds no set (none in its top directories, nor one with a \
                     set.yaml deeper) and no skills or themes directory"
                ),
                false => why,
            });
        }
        if (self.local_packages.iter()).any(|known| same_directory(known, &directory)) {
            return Err(format!("{} is already installed", shown(&directory)));
        }
        let sets = package_sets(&directory, &held)?;
        let path = self
            .path
            .clone()
            .ok_or("no settings file: HOME is not set")?;
        let mut object = read_object(&path)?;
        let entries = command_sets(&object).map_err(|()| {
            format!(
                "{}: commandSets must be a list of directories",
                shown(&path)
            )
        })?;
        let mut packages = paths(&object, "packages").map_err(|()| {
            format!(
                "{}: packages must be a list of git repositories and directories",
                shown(&path)
            )
        })?;
        let brought = |known: &Path| (held.iter()).any(|set| same_directory(known, set));
        let (moved, kept): (Vec<String>, Vec<String>) =
            (entries.into_iter()).partition(|entry| brought(&self.resolve(entry)));
        let moved: Vec<PathBuf> = moved.iter().map(|entry| self.resolve(entry)).collect();
        let others = (self.command_sets.iter())
            .filter(|known| !moved.contains(known) && self.site_package(known).is_none());
        for set in &sets {
            let name = Some(&set.name);
            if let Some(known) = others
                .clone()
                .find(|known| Set::name_of(known).as_ref() == name)
            {
                return Err(format!(
                    "a command set named {} is installed from {}; remove it first",
                    set.name,
                    known.display()
                ));
            }
        }
        if !moved.is_empty() {
            object.insert("commandSets".into(), json!(kept));
        }
        packages.push(scramjet::os::tilde(&directory));
        object.insert("packages".into(), json!(packages));
        write_object(&path, object)?;
        self.command_sets.retain(|known| !moved.contains(known));
        (self.command_sets).extend(sets.iter().map(|set| set.directory.clone()));
        self.skills.extend(skills.clone());
        self.themes.extend(themes.clone());
        self.local_packages.push(directory.clone());
        self.add_site_packages_again();
        let moved = (sets.iter())
            .filter(|set| {
                moved
                    .iter()
                    .any(|known| same_directory(known, &set.directory))
            })
            .map(|set| set.name.clone())
            .collect();
        Ok(Installed::Package {
            directory,
            sets,
            moved,
            skills,
            themes,
        })
    }

    /// Adds `set` to `commandSets`.
    fn install_set(&mut self, set: Set) -> Result<Set, String> {
        let path = self
            .path
            .clone()
            .ok_or("no settings file: HOME is not set")?;
        let mut object = read_object(&path)?;
        let mut entries = command_sets(&object).map_err(|()| {
            format!(
                "{}: commandSets must be a list of directories",
                shown(&path)
            )
        })?;
        let known = (entries.iter())
            .map(|entry| self.resolve(entry))
            .chain(self.user_sets().cloned())
            .find(|known| {
                same_directory(known, &set.directory)
                    || Set::name_of(known).is_some_and(|name| name == set.name)
            });
        if let Some(known) = known {
            return Err(match same_directory(&known, &set.directory) {
                true => format!("{} is already installed", set.name),
                false => format!(
                    "a command set named {} is installed from {}; remove it first",
                    set.name,
                    known.display()
                ),
            });
        }
        entries.push(scramjet::os::tilde(&set.directory));
        object.insert("commandSets".into(), json!(entries));
        write_object(&path, object)?;
        self.command_sets.push(set.directory.clone());
        self.add_site_packages_again();
        Ok(set)
    }

    /// Adds to `command_sets` the sets in each package's clone and directory, and to `skills`
    /// and `themes` its `skills` and `themes` directories.
    pub(super) fn add_packages(&mut self) {
        let mut loaded = Vec::new();
        for source in &self.packages {
            let Some(root) = &self.clones else {
                (self.warnings).push(format!(
                    "{}: not loaded, as neither XDG_DATA_HOME nor HOME is set",
                    source.written
                ));
                continue;
            };
            let directory = source.clone_directory(root);
            let mut failed = None;
            let mut fetched = false;
            if self.cloning && packages::clear_interrupted(&directory, root).unwrap_or(false) {
                eprintln!("Removed {}, left by a clone cut short", shown(&directory));
            }
            if self.cloning && !directory.exists() {
                eprintln!("Cloning {} into {}…", source.written, shown(&directory));
                failed = packages::clone(source, &directory, root).err();
                if failed.is_none() {
                    fetched = true;
                    let (downloaded, missing) = crate::agent_cli::programs::fetch(&directory);
                    for line in downloaded {
                        eprintln!("{line}");
                    }
                    for why in missing {
                        (self.warnings).push(format!(
                            "{}: not downloaded: {why}; `scramjet update {}` tries again",
                            source.written, source.written
                        ));
                    }
                }
            }
            match directory.is_dir() {
                false => self.warnings.push(format!(
                    "{}: not cloned into {}{}; `scramjet update` clones it",
                    source.written,
                    shown(&directory),
                    failed.map(|why| format!(" ({why})")).unwrap_or_default()
                )),
                true => {
                    if self.cloning && !fetched {
                        for program in crate::agent_cli::programs::missing(&directory) {
                            self.warnings.push(format!(
                                "{0}: {program} has not been downloaded from its release; \
                                 `scramjet update {0}` downloads it, or says what stops it",
                                source.written
                            ));
                        }
                    }
                    loaded.push((source.written.clone(), directory))
                }
            }
        }
        for directory in &self.local_packages {
            match directory.is_dir() {
                false => self.warnings.push(format!(
                    "{0}: not a directory; `scramjet remove {0}` takes it out of packages",
                    shown(directory)
                )),
                true => loaded.push((shown(directory), directory.clone())),
            }
        }
        for (written, directory) in loaded {
            let sets = sets_in(&directory);
            let (skills, themes) = extras(&directory);
            if sets.is_empty() && skills.is_none() && themes.is_none() {
                self.warnings.push(match scramjet_1_extension(&directory) {
                    Some(why) => format!("{written}: {} {why}", shown(&directory)),
                    None => format!(
                        "{written}: {} holds no command set, skills or themes",
                        shown(&directory)
                    ),
                });
            }
            self.command_sets.extend(sets);
            self.skills.extend(skills);
            self.themes.extend(themes);
        }
        self.add_site_packages();
    }

    /// Adds the package directories `SCRAMJET_PACKAGES` names, as `add_packages` adds those of
    /// `packages`, their programs in place. Left out: those `disabledPackages` names (by the
    /// directory's name or a set's it brings), and those the user's own shadow, a package of the
    /// directory's name or a set of a name of one it brings, or an earlier site package's set.
    fn add_site_packages(&mut self) {
        let Some(given) = std::env::var_os(SITE_PACKAGES) else {
            return;
        };
        for directory in std::env::split_paths(&given) {
            if directory.as_os_str().is_empty() {
                continue;
            }
            let directory = std::path::absolute(&directory).unwrap_or(directory);
            if let Err(error) = std::fs::read_dir(&directory) {
                (self.warnings).push(format!(
                    "{SITE_PACKAGES}: {}: {error}; not loaded",
                    shown(&directory)
                ));
                continue;
            }
            let sets = sets_in(&directory);
            let name = package_name(&directory);
            let set_names: Vec<String> = sets.iter().filter_map(|set| Set::name_of(set)).collect();
            let disabled = |name: &String| self.disabled_packages.contains(name);
            if disabled(&name) || set_names.iter().any(disabled) {
                continue;
            }
            let user_packages = (self.packages.iter())
                .filter_map(|source| {
                    Some(package_name(
                        &source.clone_directory(self.clones.as_deref()?),
                    ))
                })
                .chain(self.local_packages.iter().map(|known| package_name(known)));
            let shadowing_set = (self.command_sets.iter())
                .any(|known| Set::name_of(known).is_some_and(|known| set_names.contains(&known)));
            if user_packages.into_iter().any(|known| known == name) || shadowing_set {
                continue;
            }
            let (skills, themes) = extras(&directory);
            if sets.is_empty() && skills.is_none() && themes.is_none() {
                (self.warnings).push(format!(
                    "{SITE_PACKAGES}: {} holds no command set, skills or themes",
                    shown(&directory)
                ));
                continue;
            }
            self.command_sets.extend(sets);
            self.skills.extend(skills);
            self.themes.extend(themes);
            self.site_packages.push(directory);
        }
    }

    /// The site's packages read again, once the user installed what may shadow one.
    fn add_site_packages_again(&mut self) {
        for directory in std::mem::take(&mut self.site_packages) {
            self.command_sets.retain(|set| !set.starts_with(&directory));
            let (skills, themes) = (directory.join("skills"), directory.join("themes"));
            self.skills.retain(|known| *known != skills);
            self.themes.retain(|known| *known != themes);
        }
        let prefix = format!("{SITE_PACKAGES}: ");
        self.warnings
            .retain(|warning| !warning.starts_with(&prefix));
        self.add_site_packages();
    }

    /// The site's package that brings `set`.
    pub(in crate::agent_cli) fn site_package(&self, set: &Path) -> Option<&Path> {
        (self.site_packages.iter())
            .map(PathBuf::as_path)
            .find(|directory| set.starts_with(directory))
    }

    /// The site's package `reference` names: its directory, its directory's name, or a set's it
    /// brings.
    pub(in crate::agent_cli) fn site_package_named(&self, reference: &str) -> Option<&Path> {
        let given = std::path::absolute(reference).ok();
        let by_directory = (self.site_packages.iter()).find(|directory| {
            package_name(directory) == reference
                || given
                    .as_deref()
                    .is_some_and(|given| same_directory(directory, given))
        });
        let by_set = || {
            (self.command_sets.iter())
                .filter(|set| Set::name_of(set).is_some_and(|name| name == reference))
                .find_map(|set| self.site_package(set))
        };
        by_directory.map(PathBuf::as_path).or_else(by_set)
    }

    /// The sets the user installed, those of the site's packages left out.
    fn user_sets(&self) -> impl Iterator<Item = &PathBuf> {
        (self.command_sets.iter()).filter(|set| self.site_package(set).is_none())
    }

    /// The package directory `reference` names, taken out of `packages` with what it brought.
    /// `None` when it names none.
    pub(in crate::agent_cli) fn remove_local_package(
        &mut self,
        reference: &str,
    ) -> Result<Option<PathBuf>, String> {
        let given = match scramjet::os::after_tilde(reference).zip(std::env::home_dir()) {
            Some((rest, home)) => scramjet::os::join(&home, rest),
            None => std::path::absolute(reference).map_err(|e| e.to_string())?,
        };
        let Some(directory) = (self.local_packages.iter())
            .find(|known| same_directory(known, &given))
            .cloned()
        else {
            return Ok(None);
        };
        let path = self
            .path
            .clone()
            .ok_or("no settings file: HOME is not set")?;
        let mut object = read_object(&path)?;
        let mut entries = paths(&object, "packages").map_err(|()| {
            format!(
                "{}: packages must be a list of git repositories and directories",
                shown(&path)
            )
        })?;
        entries.retain(|entry| {
            Source::parse(entry).is_some() || !same_directory(&self.resolve(entry), &directory)
        });
        object.insert("packages".into(), json!(entries));
        write_object(&path, object)?;
        self.local_packages.retain(|known| *known != directory);
        self.command_sets.retain(|set| !set.starts_with(&directory));
        let (skills, themes) = (directory.join("skills"), directory.join("themes"));
        self.skills.retain(|known| *known != skills);
        self.themes.retain(|known| *known != themes);
        self.add_site_packages_again();
        Ok(Some(directory))
    }

    /// The package directory that brings `set`.
    pub(in crate::agent_cli) fn local_package(&self, set: &Path) -> Option<&Path> {
        (self.local_packages.iter())
            .map(PathBuf::as_path)
            .find(|directory| set.starts_with(directory))
    }

    /// Where packages are cloned.
    pub(in crate::agent_cli) fn clones(&self) -> Result<&Path, String> {
        (self.clones.as_deref()).ok_or_else(|| {
            "no directory for packages: neither XDG_DATA_HOME nor HOME is set".into()
        })
    }

    /// The installed package `source` names (in any of its forms, at any ref), or the one that
    /// brings the command set named `source`.
    pub(in crate::agent_cli) fn package(&self, source: &str) -> Option<&Source> {
        if let Some(Ok(source)) = Source::parse(source) {
            let identity = source.identity();
            return self
                .packages
                .iter()
                .find(|known| known.identity() == identity);
        }
        let root = self.clones.as_deref()?;
        let set =
            (self.user_sets()).find(|set| Set::name_of(set).is_some_and(|name| name == source))?;
        (self.packages.iter()).find(|known| set.starts_with(known.clone_directory(root)))
    }

    /// Adds `source`, cloned with its `sets`, to `packages`.
    pub(in crate::agent_cli) fn add_package(
        &mut self,
        source: Source,
        sets: Vec<PathBuf>,
    ) -> Result<(), String> {
        let path = self
            .path
            .clone()
            .ok_or("no settings file: HOME is not set")?;
        let mut object = read_object(&path)?;
        let mut entries = paths(&object, "packages").map_err(|()| {
            format!(
                "{}: packages must be a list of git repositories and directories",
                shown(&path)
            )
        })?;
        entries.push(source.written.clone());
        object.insert("packages".into(), json!(entries));
        write_object(&path, object)?;
        let (skills, themes) = extras(&source.clone_directory(self.clones()?));
        self.packages.push(source);
        self.command_sets.extend(sets);
        self.skills.extend(skills);
        self.themes.extend(themes);
        self.add_site_packages_again();
        Ok(())
    }

    /// Removes `source`, as `package` found it, from `packages`. Returns its clone's directory,
    /// which is left for the caller to delete.
    pub(in crate::agent_cli) fn remove_package(
        &mut self,
        source: &Source,
    ) -> Result<PathBuf, String> {
        let path = self
            .path
            .clone()
            .ok_or("no settings file: HOME is not set")?;
        let directory = source.clone_directory(self.clones()?);
        let mut object = read_object(&path)?;
        let mut entries = paths(&object, "packages").map_err(|()| {
            format!(
                "{}: packages must be a list of git repositories and directories",
                shown(&path)
            )
        })?;
        let identity = source.identity();
        entries.retain(|entry| {
            !matches!(Source::parse(entry), Some(Ok(known)) if known.identity() == identity)
        });
        object.insert("packages".into(), json!(entries));
        write_object(&path, object)?;
        self.packages.retain(|known| known.identity() != identity);
        self.command_sets.retain(|set| !set.starts_with(&directory));
        self.skills.retain(|known| !known.starts_with(&directory));
        self.themes.retain(|known| !known.starts_with(&directory));
        self.add_site_packages_again();
        Ok(directory)
    }

    /// Removes from `commandSets` the set named `reference`, or installed from that directory,
    /// else those installed from inside it. Returns the directories they were installed from.
    pub(in crate::agent_cli) fn remove_set(
        &mut self,
        reference: &str,
    ) -> Result<Vec<PathBuf>, String> {
        let path = self
            .path
            .clone()
            .ok_or("no settings file: HOME is not set")?;
        let mut object = read_object(&path)?;
        let mut entries = command_sets(&object).map_err(|()| {
            format!(
                "{}: commandSets must be a list of directories",
                shown(&path)
            )
        })?;
        // `~` too, which Windows' shells leave as typed.
        let given = match scramjet::os::after_tilde(reference).zip(std::env::home_dir()) {
            Some((rest, home)) => Some(scramjet::os::join(&home, rest)),
            None => std::path::absolute(reference).ok(),
        };
        let position = entries.iter().position(|entry| {
            let known = self.resolve(entry);
            Set::name_of(&known).is_some_and(|name| name == reference)
                || known.file_name().is_some_and(|name| name == reference)
                || given
                    .as_deref()
                    .is_some_and(|given| same_directory(&known, given))
        });
        let removed: Vec<String> = match position {
            Some(position) => vec![entries.remove(position)],
            None => {
                let holder = given
                    .as_deref()
                    .and_then(|given| std::fs::canonicalize(given).ok());
                let held = |entry: &String| {
                    let known = std::fs::canonicalize(self.resolve(entry));
                    holder
                        .as_deref()
                        .zip(known.ok())
                        .is_some_and(|(holder, known)| known.starts_with(holder) && known != holder)
                };
                let (held, kept) = entries.into_iter().partition(held);
                entries = kept;
                held
            }
        };
        if removed.is_empty() {
            return Err(format!(
                "no installed command set is named {reference} or installed from there"
            ));
        }
        let removed: Vec<PathBuf> = removed.iter().map(|entry| self.resolve(entry)).collect();
        object.insert("commandSets".into(), json!(entries));
        write_object(&path, object)?;
        (self.command_sets).retain(|directory| !removed.contains(directory));
        self.add_site_packages_again();
        Ok(removed)
    }
}

/// The variable naming the directories of the packages a site offers, separated as in `PATH`.
pub(in crate::agent_cli) const SITE_PACKAGES: &str = "SCRAMJET_PACKAGES";

/// A package's name: its directory's, as an archive's is unpacked under and a clone's ends in, or
/// its parent's when the directory is named as a version (`directory_name`).
fn package_name(directory: &Path) -> String {
    directory_name(directory).unwrap_or_default()
}

/// What `install_directory` installed.
pub(in crate::agent_cli) enum Installed {
    Set(Set),
    /// A package directory, with the names of its sets that were in `commandSets` before.
    Package {
        directory: PathBuf,
        sets: Vec<Set>,
        moved: Vec<String>,
        skills: Option<PathBuf>,
        themes: Option<PathBuf>,
    },
}

/// A package's `skills` and `themes` directories, those it has.
pub(in crate::agent_cli) fn extras(package: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let directory = |name| Some(package.join(name)).filter(|path| path.is_dir());
    (directory("skills"), directory("themes"))
}

/// What to say of a `package` that brings nothing here when it is a Scramjet 1 extension:
/// a `package.json` with a `pi` manifest.
pub(in crate::agent_cli) fn scramjet_1_extension(package: &Path) -> Option<&'static str> {
    let text = std::fs::read(package.join("package.json")).ok()?;
    let manifest: serde_json::Value = serde_json::from_slice(&text).ok()?;
    manifest.get("pi")?.is_object().then_some(
        "is a Scramjet 1 extension (its package.json has a \"pi\" manifest), which cannot run \
         here; install the package's version for this Scramjet instead, if it has one",
    )
}

/// The sets `held` in the package `directory`, refused when two share a name.
pub(in crate::agent_cli) fn package_sets(
    directory: &Path,
    held: &[PathBuf],
) -> Result<Vec<Set>, String> {
    let sets: Vec<Set> = (held.iter())
        .map(|set| Set::at(set, Origin::Installed))
        .collect::<Result<_, _>>()?;
    for (number, set) in sets.iter().enumerate() {
        if let Some(other) = sets[..number].iter().find(|other| other.name == set.name) {
            return Err(format!(
                "{} holds two command sets named {}: {} and {}",
                directory.display(),
                set.name,
                other.directory.display(),
                set.directory.display()
            ));
        }
    }
    Ok(sets)
}

/// Whether `a` and `b` are the same directory, also through links.
pub(in crate::agent_cli) fn same_directory(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(a), Ok(b)) if a == b
        )
}
