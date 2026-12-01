//! Loading a program: the root file and every file it imports (LANGUAGE.md A15).

use crate::ast::{self, Item};
use crate::diag::{Diagnostic, Span};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Every loaded source file, laid out in one span space: file `i` owns the
/// byte range starting at its `base`, so a `Span` alone identifies its file.
#[derive(Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

struct SourceFile {
    path: String,
    src: String,
    base: usize,
}

impl SourceMap {
    /// Adds a file; returns the base its spans start at.
    pub fn add(&mut self, path: String, src: String) -> usize {
        let base = self.files.last().map_or(0, |f| f.base + f.src.len() + 1);
        self.files.push(SourceFile { path, src, base });
        base
    }

    /// Renders a diagnostic against the file its span is in.
    pub fn render(&self, d: &Diagnostic) -> String {
        match self.files.iter().rev().find(|f| f.base <= d.span.start) {
            Some(f) => {
                let local = Diagnostic {
                    span: Span::new(d.span.start - f.base, d.span.end.saturating_sub(f.base)),
                    ..d.clone()
                };
                local.render(&f.path, &f.src)
            }
            None => format!("error: {}\n", d.message),
        }
    }
}

pub struct Module {
    /// Dotted path from the root file's directory, e.g. `finance.options`.
    /// The root module's name is its file stem.
    pub name: String,
    pub ast: ast::Program,
    /// The module each `import` item loads, in item order (indices into the
    /// list `load` returns).
    pub imports: Vec<usize>,
}

/// Loads `root` and everything it imports. Modules are in dependency order:
/// each after the modules it imports, so the root is last.
pub fn load(root: &Path, map: &mut SourceMap) -> Result<Vec<Module>, Diagnostic> {
    let dir = root.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut loader = Loader {
        map,
        modules: Vec::new(),
        done: HashMap::new(),
        stack: Vec::new(),
        root_dir: dir.canonicalize().unwrap_or(dir),
    };
    loader.visit(root, None)?;
    Ok(loader.modules)
}

struct Loader<'m> {
    map: &'m mut SourceMap,
    modules: Vec<Module>,
    done: HashMap<PathBuf, usize>,
    /// Files being loaded, for cycle detection: (path, module name).
    stack: Vec<(PathBuf, String)>,
    root_dir: PathBuf,
}

impl Loader<'_> {
    /// `from`: the `import` that asked for this file (none for the root).
    fn visit(&mut self, path: &Path, from: Option<Span>) -> Result<usize, Diagnostic> {
        let at = from.unwrap_or_default();
        let Ok(canonical) = path.canonicalize() else {
            return Err(Diagnostic::new(
                at,
                format!("can't find `{}`", path.display()),
            ));
        };
        if let Some(&id) = self.done.get(&canonical) {
            return Ok(id);
        }
        let name = self.module_name(&canonical, from.is_none());
        if let Some(i) = self.stack.iter().position(|(p, _)| p == &canonical) {
            let mut cycle: Vec<&str> = self.stack[i..].iter().map(|(_, n)| n.as_str()).collect();
            cycle.push(&name);
            return Err(Diagnostic::new(
                at,
                format!("import cycle: {}", cycle.join(" -> ")),
            ));
        }
        let src = std::fs::read_to_string(&canonical)
            .map_err(|e| Diagnostic::new(at, format!("can't read `{}`: {e}", path.display())))?;
        let base = self.map.add(path.display().to_string(), src.clone());
        let ast = crate::parser::parse(crate::lexer::lex_at(&src, base)?)?;

        self.stack.push((canonical.clone(), name.clone()));
        let dir = canonical
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let mut imports = Vec::new();
        for item in &ast.items {
            if let Item::Import(imp) = item {
                let mut target = dir.clone();
                for seg in &imp.path {
                    target.push(&seg.name);
                }
                target.set_extension("fr");
                imports.push(self.visit(&target, Some(imp.span))?);
            }
        }
        self.stack.pop();

        self.modules.push(Module { name, ast, imports });
        let id = self.modules.len() - 1;
        self.done.insert(canonical, id);
        Ok(id)
    }

    fn module_name(&self, path: &Path, root: bool) -> String {
        let stem = || {
            path.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        if root {
            return stem();
        }
        match path.strip_prefix(&self.root_dir) {
            Ok(rel) => rel
                .with_extension("")
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("."),
            Err(_) => stem(),
        }
    }
}
