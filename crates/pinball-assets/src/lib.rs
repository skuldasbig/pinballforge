//! Asset-Parser (Archive, PE-Resources der Pinball.exe, PINBALL.DAT, FONT.DAT, WAV, Validierung).

#[cfg(feature = "archive")]
pub mod archive;
pub mod crc;
pub mod dat;
pub mod pe;
pub mod select;
#[cfg(any(test, feature = "test-assets"))]
pub mod testing;
pub mod validate;
pub mod wav;
