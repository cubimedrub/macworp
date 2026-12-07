/// One entry of the catalog as a card
mod card;
/// The dialog of one entry with the Install button
mod detail;
/// The Hub page: the catalog with search and filters
pub mod index;

// Re-export pages for easier access
pub use index::Index as HubIndex;
