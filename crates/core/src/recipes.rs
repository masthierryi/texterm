//! The recipes to compile LaTeX, which live in `recipes.toml`.
//!
//! A recipe is a list of commands run in order. In the file, each one is a table with
//! `name`, `steps` (one command for each text, with quotes as in a terminal) and
//! `options`, which is "optimized", "draft" or nothing.
//!
//! In: the text of the file, in `parse_recipes`; out: `Vec<CompileRecipe>`, in the order
//! of the file. `recipe_template` goes the way back and writes the file of the first
//! time. No command goes through a shell.
use crate::files::{folders::config_dir, schema};
use std::{io, path::PathBuf};

/// The version of the format of `recipes.toml`.
pub const SCHEMA: i64 = 1;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct CompileStep {
    pub program: String,
    pub args: Vec<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecipeOption {
    Optimized,
    Draft,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompileRecipe {
    pub option: Option<RecipeOption>,
    pub name: String,
    pub steps: Vec<CompileStep>,
}
pub fn recipes_path() -> PathBuf {
    config_dir().join("recipes.toml")
}

fn command_word(word: &str) -> String {
    if !word.is_empty() && !word.contains([' ', '\t', '\n', '\r', '\'', '"', '\\']) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}

pub fn recipe_template(recipes: &[CompileRecipe]) -> String {
    let mut text = format!("{} = {SCHEMA}\n", schema::KEY);
    text.push_str(
        r#"# Template for custom recipes:
# [my_custom_recipe]
# name = "My Custom Recipe"
# options = ["optimized"] # Optional: "optimized", "draft", or omit for literal step execution
# steps = ["lualatex", "biber", "lualatex"]
#
# Optimized builds cache preambles and skip settled passes.
# Commands run without a shell. Quote paths with spaces using single quotes.
# %DOC% includes the extension. %DOC_NO_EXT% omits it.
# Save to reload, then select a default recipe in Settings under LaTeX.
"#,
    );
    let defaults = recipe_presets();
    let notes = [
        "Runs LuaLaTeX once.",
        "Runs LuaLaTeX and Biber to resolve citations.",
        "Runs LuaLaTeX until references settle, with preamble caching.",
        "Runs pdfLaTeX until references settle, with preamble caching.",
        "Runs XeLaTeX until references settle, with preamble caching.",
        "Runs Tectonic with the document path supplied by the runner.",
    ];
    for (index, recipe) in recipes.iter().enumerate() {
        if let Some((_, note)) = defaults
            .iter()
            .zip(notes)
            .find(|(default, _)| *default == recipe)
        {
            text.push_str(&format!("\n# {note}\n"));
        }
        text.push_str(&format!(
            "\n[recipe_{}]\nname = {}\n",
            index + 1,
            toml_edit::Value::from(recipe.name.as_str())
        ));
        if let Some(option) = recipe.option {
            let mode = match option {
                RecipeOption::Optimized => "optimized",
                RecipeOption::Draft => "draft",
            };
            text.push_str(&format!("options = [\"{mode}\"]\n"));
        }
        text.push_str("steps = [\n");
        for step in &recipe.steps {
            let command = std::iter::once(&step.program)
                .chain(&step.args)
                .map(|word| command_word(word))
                .collect::<Vec<_>>()
                .join(" ");
            text.push_str(&format!("    {},\n", toml_edit::Value::from(command)));
        }
        text.push_str("]\n");
    }
    text
}

fn command_step(command: &str) -> Option<CompileStep> {
    let mut tokens = Vec::new();
    let mut token = String::new();
    let mut quote = None;
    let mut started = false;
    let mut chars = command.chars().peekable();
    while let Some(ch) = chars.next() {
        if quote == Some(ch) {
            quote = None;
        } else if quote.is_none() && matches!(ch, '\'' | '"') {
            quote = Some(ch);
            started = true;
        } else if ch == '\\'
            && quote != Some('\'')
            && chars.peek().is_some_and(|&next| {
                matches!(next, '"' | '\\')
                    || quote.is_none() && (next.is_whitespace() || next == '\'')
            })
        {
            token.push(chars.next()?);
            started = true;
        } else if ch.is_whitespace() && quote.is_none() {
            if started {
                tokens.push(std::mem::take(&mut token));
                started = false;
            }
        } else {
            token.push(ch);
            started = true;
        }
    }
    if quote.is_some() {
        return None;
    }
    if started {
        tokens.push(token);
    }
    let mut words = tokens.into_iter();
    Some(CompileStep {
        program: words.next()?,
        args: words.collect(),
    })
}

pub fn parse_recipes(text: &str) -> io::Result<Vec<CompileRecipe>> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, RECIPE_INVALID);
    let doc: toml::Table = toml::from_str(text).map_err(io::Error::other)?;
    let words = |value: Option<&toml::Value>| -> Option<Vec<String>> {
        let list = value?.as_array()?.iter();
        list.map(|v| v.as_str().map(str::to_owned)).collect()
    };
    let mut recipes: Vec<CompileRecipe> = Vec::new();
    for (key, item) in &doc {
        if key == schema::KEY {
            continue;
        }
        let name = item
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or_else(invalid)?;
        let steps = words(item.get("steps")).ok_or_else(invalid)?;
        let steps: Option<Vec<_>> = steps.iter().map(|text| command_step(text)).collect();
        let option = match item.get("options") {
            None => None,
            Some(options) => match words(Some(options)).as_deref() {
                Some([]) => None,
                Some([one]) if one == "optimized" => Some(RecipeOption::Optimized),
                Some([one]) if one == "draft" => Some(RecipeOption::Draft),
                _ => return Err(invalid()),
            },
        };
        let is_taken = matches!(name, "last_used" | AUTO_RECIPE)
            || recipes.iter().any(|other| other.name == name);
        let steps = steps.filter(|s| !s.is_empty()).ok_or_else(invalid)?;
        if name.trim().is_empty() || is_taken || steps.iter().any(|s| s.program.trim().is_empty()) {
            return Err(invalid());
        }
        recipes.push(CompileRecipe {
            option,
            name: name.into(),
            steps,
        });
    }
    if recipes.is_empty() {
        return Err(invalid());
    }
    Ok(recipes)
}

const RECIPE_INVALID: &str = "Give each recipe a unique name other than last_used or auto and at least one step with balanced quotes. Options can contain either optimized or draft.";

// The names of the factory recipes are also keys in settings that already exist.
/// It is not a recipe: the document is read before each compilation to make one.
pub const AUTO_RECIPE: &str = "auto";
pub const LUA_RECIPE: &str = "LuaLaTeX";
const BIBER_RECIPE: &str = "LuaLaTeX + Biber";
const TECTONIC_RECIPE: &str = "Tectonic";
const OPTIMIZED_RECIPES: [(&str, &str); 3] = [
    ("LuaLaTeX (optimized)", "lualatex"),
    ("pdfLaTeX (optimized)", "pdflatex"),
    ("XeLaTeX (optimized)", "xelatex"),
];

pub fn recipe_presets() -> Vec<CompileRecipe> {
    let lua = CompileStep {
        program: "lualatex".into(),
        args: ["-interaction=nonstopmode", "-synctex=1", "%DOC%"]
            .map(String::from)
            .into(),
    };
    let mut recipes = vec![
        CompileRecipe {
            name: LUA_RECIPE.into(),
            option: None,
            steps: vec![lua.clone()],
        },
        CompileRecipe {
            name: BIBER_RECIPE.into(),
            option: Some(RecipeOption::Optimized),
            steps: vec![
                lua.clone(),
                CompileStep {
                    program: "biber".into(),
                    args: vec!["%DOC_NO_EXT%".into()],
                },
                lua.clone(),
                lua.clone(),
            ],
        },
    ];
    for (name, program) in OPTIMIZED_RECIPES {
        let step = CompileStep {
            program: program.into(),
            args: lua.args.clone(),
        };
        recipes.push(CompileRecipe {
            name: name.into(),
            option: Some(RecipeOption::Optimized),
            steps: vec![step.clone(), step],
        });
    }
    recipes.push(CompileRecipe {
        name: TECTONIC_RECIPE.into(),
        option: None,
        steps: vec![CompileStep {
            program: "tectonic".into(),
            args: vec![],
        }],
    });
    recipes
}

#[test]
fn recipes_go_to_the_file_and_back() {
    let mut recipes = recipe_presets();
    assert_eq!(recipes[1].steps.len(), 4);
    assert_eq!(recipes[1].steps[1].args, ["%DOC_NO_EXT%"]);
    recipes[1].name = "Ação 🙂".into();
    recipes[1].steps[0].program = r"C:\TeX Live\lualatex.exe".into();
    recipes[2].option = Some(RecipeOption::Draft);
    let text = recipe_template(&recipes);
    assert!(text.contains("[recipe_1]"));
    assert_eq!(parse_recipes(&text).unwrap(), recipes);
}

#[test]
fn default_recipes_are_explained_without_changing_their_values() {
    let recipes = recipe_presets();
    let text = recipe_template(&recipes);
    assert!(text.contains("# Runs LuaLaTeX once."));
    assert!(text.contains("# Runs LuaLaTeX and Biber"));
    assert_eq!(parse_recipes(&text).unwrap(), recipes);
}

#[test]
fn a_command_is_split_as_in_a_terminal() {
    let step =
        command_step(r#""C:\Program Files\latex.exe" 'my file' --output="some folder" "" %DOC%"#)
            .unwrap();
    assert_eq!(step.program, r"C:\Program Files\latex.exe");
    assert_eq!(step.args, ["my file", "--output=some folder", "", "%DOC%"]);
    assert!(command_step("'unclosed").is_none());
}

#[test]
fn wrong_recipes_are_refused() {
    let one = "[a]\nname = 'A'\nsteps = ['xelatex']\n";
    assert_eq!(parse_recipes(one).unwrap()[0].option, None);
    for wrong in [
        "schema_version = 1",
        "[a]\nname = 'auto'\nsteps = ['x']",
        "[a]\nname = 'A'\nsteps = []",
        "[a]\nname = 'A'\nsteps = ['']",
        &format!("{one}[b]\nname = 'A'\nsteps = ['x']"),
        &format!("{one}options = ['bad']"),
        &format!("{one}options = ['draft', 'optimized']"),
        &format!("{one}options = 'draft'"),
    ] {
        assert!(parse_recipes(wrong).is_err(), "{wrong}");
    }
}
