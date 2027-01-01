//! Saving a download through Save As, for plugins with the `http` and `files` grants.

use crate::{
   download::fetch_bytes,
   sunbird::plugin::{files::save_as, ui::toast},
};

pub async fn save(url: &str, name: String) {
   let result = async {
      let bytes = fetch_bytes(url).await?;
      let Some(file) = save_as(name).await.map_err(|err| format!("{err:?}"))? else {
         return Ok(false);
      };
      for chunk in bytes.chunks(256 << 10) {
         file.write(chunk.to_vec()).await.map_err(|err| format!("{err:?}"))?;
      }
      Ok::<_, String>(true)
   };
   match result.await {
      Ok(true) => toast("Saved"),
      Ok(false) => {},
      Err(err) => toast(&format!("Could not save: {err}")),
   }
}
