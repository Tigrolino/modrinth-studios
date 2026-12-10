# What's in Sylvite

Everything here is on top of the normal Modrinth App. If something isn't listed, it works the same as in the official app.

## Client installations

Create instance has a **Client installation** option for playing other Minecraft clients from the app: **Lunar Client**, **LabyMod**, **NoRisk Client** and **Horizon** (Minecraft 26.3 rewritten in Rust). Pick a client, a version and, where the client has one, a module, pack, channel or build. The client downloads in the background and shows up in the downloads menu.

They work like your other instances, and each gets its own tabs:

- **Lunar Client** and **LabyMod**: their latest news. Lunar's cosmetics, emotes and badges load in game.
- **NoRisk Client**: news and a Capes page to browse, preview and equip capes. It signs in to NoRisk with your Minecraft account.
- **Horizon**: a Home page with popular content from Horizon's registry, its own Content tab and a patch notes timeline. Your skin and account come along.

Lunar + Fabric, Lunar + Forge and NoRisk keep the normal Content tab, so you can add mods from Modrinth next to the client's own. When creating, **Copy from …** brings your servers, settings, resource packs, shader packs and mods over from the client's own launcher, and the **Client** tab in instance settings lets you switch versions within the client, check for updates and copy again later.

Client installations are unofficial. Each client is launched the way its own launcher does it, so one can break for a while when it changes. Check for updates in the Client tab fixes most problems.

## News

The News panel also shows Sylvite's own update articles, and both kinds of article open inside the app instead of the browser. The article for a big update opens once by itself the first time you start that version.

## CurseForge modpacks

Drop a CurseForge modpack export (.zip) onto the app, or pick it under Create instance → Upload a modpack, to install it. CurseForge only lists a pack's mods by number and needs an API key to download them, so Sylvite finds each mod on Modrinth by name instead and uses the version made for the pack's Minecraft version and loader. The pack's settings, worlds and other files are copied as they are. Before installing, it shows how many mods it found and links the ones that aren't on Modrinth so you can download them yourself. Versions can differ slightly from the original pack.

## Hosting your own servers

The Servers tab is called Hosting here, and besides Modrinth Hosting it can show servers from any [Pterodactyl](https://pterodactyl.io) panel. Each server in the list is labeled so you can tell which is which.

To add a panel, press "Connect panel" on the Hosting page and enter the panel's address and a client API key. You can create the key on your panel under Account → API Credentials, and it starts with `ptlc_`. You don't need a Modrinth account for any of this. If you aren't logged in, the Hosting page just shows your Pterodactyl servers.

Pterodactyl servers open in the same pages Modrinth Hosting uses, so you get:

- the live console, with start, stop and restart
- the file manager, including uploading, editing and zipping or unzipping files
- backups, and schedules for automatic ones
- the content browser, to install, update and remove mods, plugins and datapacks from Modrinth
- installing Modrinth modpacks, and switching the loader or Minecraft version
- startup settings, ports, and a custom address to show instead of the IP
- inviting other users by email and choosing what they're allowed to do
- the panel's activity log, in plain language

Pumpkin servers work too, including plugins.

Sylvite saves a few things Pterodactyl has no place for, like the list of installed mods, in a hidden `.modrinth-studio` folder on the server. Don't delete it unless you want the app to forget that info.

Some things need an admin key on the panel, like changing a server's egg or its RAM and CPU limits, so the app can't do them. Those options are hidden or show a short note instead.

## Servers on this PC

Hosting → Add server → **Host on this PC** runs a Minecraft server on your own computer. Pick the software (Paper, Purpur, Folia, Leaves, Velocity, Fabric, NeoForge, Forge, Quilt, Arclight, Youer, Banner, Sponge, Vanilla or Pumpkin) and a Minecraft version, or start from a Modrinth modpack or one of your instances. Sylvite downloads the server and the right Java by itself. Progress shows in the downloads menu.

These servers open in the same pages as other hosted servers: console, content, files, backups, analytics and settings. The header shows the addresses to join from this PC, from your home network and, if it's on, from Bedrock. The ⋮ menu opens the server's folders and copies its join address.

- **Bedrock players:** one switch adds Geyser and Floodgate (Pumpkin has Bedrock built in). Files Sylvite adds are marked "Added by Sylvite" in the Content tab.
- **Several servers at once:** each server gets its own port. If two servers share one, the second moves to a free port when it starts.
- **Server settings:** who can join, ports, Java and memory, start with the PC, restart after a crash or daily, stop when empty, reset or replace the world, and delete the server.
- **Closing Sylvite:** if a server is running, Sylvite asks whether to keep it running in the tray or stop it. You can change the answer later in Settings → Behavior.
- **Pumpkin plugins:** Pumpkin's own plugins can be uploaded in the Content tab. Paper and Spigot plugins can be uploaded too: Sylvite then adds PatchBukkit, an early add-on that tries to run them, and Java 25. Simple plugins may work, most won't.

Each server lives in its own folder, named after it, with its own Java. The setup's Storage step picks where the server goes (another disk works) and can turn on automatic backups with their own location. Move the server from the General settings tab and the backups from the Backups tab. The General tab can also give a server a storage limit: the overview then shows how much of it is used, Sylvite notifies you when it's full, and an extra switch stops the server at that point. On Windows they run outside the sandbox (it blocks connections from this PC) but are still kept apart: their own folder, a memory limit, and they stop when Sylvite is closed with "Stop and close".

## Server analytics

Every server, Modrinth Hosting or Pterodactyl, has an Analytics page. It shows:

- CPU, RAM, network and players online, live, plus whether the server responds to pings and how fast
- who joined and when, how long they played, and when the server is busiest, read from the server's logs and shown in your own time zone
- stats from the world itself, like deaths, distance travelled, blocks mined and mobs killed, with records for each player and some fun facts

Live graphs only fill in while the app is open, but the player history and world stats go back as far as the server's files do.

## Play mode

Made for when you mostly play one instance. Turn it on in Settings → Features and pick the instance.

After that, the Play button in the sidebar opens a full-screen page for that instance: a big Play button, your screenshots slowly cycling in the background, your playtime and mod count, and your recent worlds and servers so you can jump right back in. The instance's other tabs are still at the top. Your library moves to its own button under Play.

Click the instance's name at the top left to switch to another one. Star the instances you play most and they stay at the top as big tiles; the rest are listed by when you last played them.

## Minecraft account in the title bar

Your Minecraft account sits in the top bar instead of the sidebar, so you can switch accounts even when the sidebar is collapsed.

## Replays

A Replays tab lists your ReplayMod and Flashback recordings from every instance in one place. You can see the map, date, players and length of each one, sort and group them, and delete several at once.

## Storage

The Storage page shows how much space each instance actually uses, split into worlds, mods, resource packs and so on.

## Running several instances

You can have more than one instance running at the same time.

## Playtime correction

If an instance crashed or was force closed, its playtime could end up wrong. You can correct it, and the fixed number is used everywhere in the app.

## Appearance

There are a lot more options for how the app looks:

- your own accent color
- a background image
- how see-through and blurred panels are
- a custom window and taskbar icon
- a custom splash screen
- a theme lock, so updates don't reset your look

## Discord status

You can choose the text and images shown on Discord while you play.

## Smaller things

- Settings shows which Modrinth App version this build is based on.
- Banners in the app can be dismissed.
- Renaming an instance doesn't break anything.
- It can be installed alongside the official Modrinth App.

## Downloads and releases

Pushing a tag like `studio-v1.4.1` builds the app for Windows, Linux and macOS (`.github/workflows/studio-release.yml`) and publishes them together as one release once all three are done. The download page in `studio-site/` is published to GitHub Pages (`.github/workflows/studio-site.yml`) and always offers the newest release, so it only needs updating when the page itself changes.

One-time setup for the page: repo Settings → Pages → Source: "GitHub Actions".

The builds aren't code-signed, so Windows shows a SmartScreen prompt and macOS needs "Open anyway". The download page explains both. On Linux the app's binary is called `Sylvite`, so the .deb and .rpm can be installed next to the official Modrinth App.

## License

Code from Modrinth keeps its original license, and changes made here use the same license as the code they're in. See the README for details. Modrinth's branding isn't used.
