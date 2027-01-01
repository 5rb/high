use plugin_harness::scenario;
use plugin_harness::Api;
use serde_json::json;
use crate::tab;
scenario!(lists_accounts_with_links, |app| {
   app.reply_with(Api::Profile { user: 50 }, 200, &json!({ "connected_accounts": [
      { "type": "github", "id": "1", "name": "me", "verified": true },
      { "type": "xbox", "id": "2", "name": "gamer", "verified": false },
   ]}));
   let shown = tab(app, 50);
   assert!(shown.contains("github: me ✓ https://github.com/me") && shown.contains("xbox: gamer\""), "{shown}");
});
