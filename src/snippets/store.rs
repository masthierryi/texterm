use crate::editor::{
    buffer::DocumentBuffer,
    snippets::{Snippets, Tabstops},
};
pub struct SnippetStore(Snippets);
impl SnippetStore {
    pub fn reference(&self) -> impl Iterator<Item = (&str, &str, &str, bool)> {
        self.0.reference()
    }
    pub fn parse(source: &str) -> Self {
        Self(Snippets::parse(source))
    }
    pub fn reload(&mut self, buffer: &DocumentBuffer) {
        self.0 = Snippets::parse(&buffer.rope.to_string());
    }
    pub fn expand(&self, buffer: &mut DocumentBuffer, auto: bool) -> Option<Tabstops> {
        self.0.expand(buffer, auto)
    }
}
