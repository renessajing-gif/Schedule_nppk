//! План задаёт семестровый объём, а не готовые часы каждой недели.
use crate::catalogs::{Id, Track};
#[derive(Debug, Clone)]
pub struct PlanRow {
    pub track: Track,
    pub semester: u8,
    pub discipline: Id,
    pub hours: u32,
}
