# high

Plugins for **Discord Phoenix**, Discord's native Rust client, on Windows. One small file with 112 plugins inside.

### [⬇ Download high.exe](https://github.com/5rb/high/releases/latest/download/high.exe)

<div dir="rtl">

## بالعربي

**high** يضيف 112 بلوقن لدسكورد فينكس على ويندوز، وكلها داخل ملف واحد.

1. اطلع من دسكورد كلياً، من الأيقونة يم الساعة.
2. نزّل **high.exe** من الرابط فوق وافتحه. البلوقنات تتركب تلقائياً، وإذا ما عندك Discord Phoenix يعرض عليك ينزّله.
3. ادخل **Settings > high > Plugins** وشغّل اللي تريده. كل البلوقنات توصل طافية.

- ويندوز ممكن يطلع تحذير لأن الملف ما عليه توقيع رقمي.
- بعض البلوقنات تطلب موافقتك على **Allow Native Code** لأنها تشغّل كود داخل دسكورد.
- من تنزل نسخة جديدة، high يسألك إذا تريد تحدّث وقت تفتح دسكورد. ما ينزّل شي قبل ما توافق.
- **للحذف:** شغّل `%LOCALAPPDATA%\high\high.exe --uninstall`

</div>

## Install

1. Quit Discord completely, from its icon near the clock.
2. Download **high.exe** and open it. It installs the plugins by itself, and offers to download Discord Phoenix if you
   don't have it.
3. Open **Settings > high > Plugins** and turn on what you want. Every plugin arrives turned off.

- Windows may show a warning, because the file is not signed.
- Some plugins ask you to **Allow Native Code**, since they run their own code inside Discord.
- When a new version is out, high asks if you want it when you open Discord. Nothing is downloaded before you say yes.
- To remove it, run `%LOCALAPPDATA%\high\high.exe --uninstall`.

It is tested with the Discord builds in [`high/web/discord.json`](high/web/discord.json). Other builds may break plugins.

## Before you use it

high is unofficial and has nothing to do with Discord. Discord's terms do not allow modified clients, so you use it at
your own risk.

## What is here

| Folder | What | License |
| --- | --- | --- |
| [`high`](high) | The loader and launcher, a modified build of [Sunbird](https://github.com/sunbird-tools/sunbird), and 56 of its plugins | EUPL 1.2 |
| [`phoenix-plugins`](phoenix-plugins) | 46 plugins written for high, most of them ported from [Vencord](https://github.com/Vendicated/Vencord) | GPL 3.0 or later |
| [`community-plugins`](community-plugins) | 10 plugins by Sunbird's community | EUPL 1.2 |
| [`high-setup`](high-setup) | A command-line installer, and [how to build everything](high-setup/README.md) | GPL 3.0 or later |

Each folder has its own `LICENSE`. Report problems with high here, not to Sunbird or Vencord. Two large Frida files for
Android that Sunbird's website uses are left out.

## Credits

high is built on [Sunbird](https://github.com/sunbird-tools/sunbird) by sunbird-tools. Many plugins are ported from
[Vencord](https://github.com/Vendicated/Vencord) by Vendicated and contributors, and from
[a fork of it](https://github.com/viciouscal/Vencord). Every plugin names its authors in its source.
