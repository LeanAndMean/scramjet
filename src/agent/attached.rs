//! Files given on the command line as `@path`, sent with the first prompt as Scramjet sends them:
//! each in a `<file name="…">` element before the prompt's text, a text file with its contents,
//! an image with its note and the image itself, fitted as `read` fits it. Images an ACP client
//! sends with a prompt go the same way, without a file.
use super::{TYPED, image, tools};
use serde_json::{Value, json};
use std::path::Path;

#[derive(Clone)]
pub struct Attached {
    /// The words shown before the prompt: `@path` for each file, `[Image #N]` for each image.
    shown: Vec<String>,
    /// The `<file>` elements.
    text: String,
    /// Responses `input_image` parts.
    images: Vec<Value>,
}

impl Attached {
    /// Reads the files at `paths`, relative to `cwd`; a leading `~` is the home directory. Empty
    /// files are left out, as Scramjet leaves them.
    pub fn read(paths: &[String], cwd: &Path) -> Result<Self, String> {
        let mut attached = Self {
            shown: (paths.iter())
                .map(|path| match path.contains(char::is_whitespace) {
                    true => format!("@\"{path}\""),
                    false => format!("@{path}"),
                })
                .collect(),
            text: String::new(),
            images: Vec::new(),
        };
        for given in paths {
            let path = tools::resolve(cwd, given);
            let name = path.display();
            let bytes = match std::fs::read(&path) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    return Err(format!("file not found: {name}"));
                }
                Err(error) => return Err(format!("cannot read {name}: {error}")),
            };
            if bytes.is_empty() {
                continue;
            }
            let element = match image::mime(&bytes) {
                Some(mime) => match image::fit(&bytes, mime) {
                    Some(fitted) => {
                        attached.images.push(fitted.image.part());
                        format!(
                            "<file name=\"{name}\">{}</file>\n",
                            fitted.note().unwrap_or_default()
                        )
                    }
                    None => format!(
                        "<file name=\"{name}\">[Image omitted: could not be resized below the \
inline image size limit.]</file>\n"
                    ),
                },
                None => {
                    let text = String::from_utf8(bytes)
                        .map_err(|_| format!("{name} is not a UTF-8 text file or an image"))?;
                    format!("<file name=\"{name}\">\n{text}\n</file>\n")
                }
            };
            attached.text.push_str(&element);
        }
        Ok(attached)
    }

    /// `images`, each the bytes of a PNG, JPEG, GIF or WebP image, fitted as `read` fits them.
    pub fn images(images: &[Vec<u8>]) -> Result<Self, String> {
        let mut attached = Self {
            shown: Vec::new(),
            text: String::new(),
            images: Vec::new(),
        };
        for (at, bytes) in images.iter().enumerate() {
            let number = at + 1;
            let mime = image::mime(bytes)
                .ok_or_else(|| format!("image {number} is not a PNG, JPEG, GIF or WebP image"))?;
            attached.shown.push(format!("[Image #{number}]"));
            match image::fit(bytes, mime) {
                Some(fitted) => {
                    if let Some(note) = fitted.note() {
                        attached
                            .text
                            .push_str(&format!("Image #{number}: {note}\n"));
                    }
                    attached.images.push(fitted.image.part());
                }
                None => attached.text.push_str(&format!(
                    "Image #{number}: [Image omitted: could not be resized below the inline \
image size limit.]\n"
                )),
            }
        }
        Ok(attached)
    }

    /// `text` sent before the next prompt, which shows as typed.
    pub(super) fn before(text: &str) -> Self {
        Self {
            shown: Vec::new(),
            text: text.to_owned(),
            images: Vec::new(),
        }
    }

    /// `prompt` as shown and recalled: the files and images, then the prompt.
    pub(super) fn typed(&self, prompt: &str) -> String {
        let mut words = self.shown.clone();
        if !prompt.is_empty() {
            words.push(prompt.to_owned());
        }
        words.join(" ")
    }

    /// The text sent with `prompt`.
    pub(super) fn sent(&self, prompt: &str) -> String {
        format!("{}{prompt}", self.text)
    }

    /// The user message that sends `prompt` with the files: its text, then the images.
    pub(super) fn message(&self, prompt: &str) -> Value {
        let text = self.sent(prompt);
        let content = match self.images.is_empty() {
            true => json!(text),
            false => {
                let mut parts = vec![json!({"type":"input_text","text":text})];
                parts.extend(self.images.iter().cloned());
                json!(parts)
            }
        };
        json!({"role":"user","content":content,TYPED:self.typed(prompt)})
    }
}

#[cfg(test)]
mod tests;
