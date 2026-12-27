#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuItem<'a, A> {
    pub action: A,
    pub label: &'a str,
    pub enabled: bool,
    pub starts_group: bool,
}
