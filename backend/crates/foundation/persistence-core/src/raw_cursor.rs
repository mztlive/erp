//! 在驱动游标原始缓冲区上逐行读取，只有解码需要实例化业务类型。

use mongodb::bson::{RawDocument, RawDocumentBuf, deserialize_from_slice};
use mongodb::{ClientSession, Cursor, SessionCursor};
use serde::de::DeserializeOwned;

use crate::{Error, Result};

pub(crate) enum RawRowCursor {
    Independent(Cursor<RawDocumentBuf>),
    Transactional(SessionCursor<RawDocumentBuf>),
}

impl RawRowCursor {
    pub(crate) async fn next<'a>(
        &'a mut self,
        session: Option<&mut ClientSession>,
    ) -> Result<Option<&'a RawDocument>> {
        Ok(match self {
            Self::Independent(cursor) => cursor.advance().await?.then(|| cursor.current()),
            Self::Transactional(cursor) => {
                let session = session.ok_or_else(Error::cursor_session_missing)?;
                cursor.advance(session).await?.then(|| cursor.current())
            },
        })
    }
}

pub(crate) fn decode<T: DeserializeOwned>(document: &RawDocument) -> Result<T> {
    // 与驱动游标的 deserialize_current 使用相同的 BSON 字节来源和错误转换。
    Ok(deserialize_from_slice(document.as_bytes()).map_err(mongodb::error::Error::from)?)
}
