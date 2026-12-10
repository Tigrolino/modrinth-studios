Hey everyone,

Sylvite can now run Minecraft servers right on your own computer. Pick what you want to play, press Create, and your friends can join a few minutes later: no websites, no command windows, no setting up Java yourself.

### TL;DR

- Host a server on this PC from **Hosting → Add server → Host on this PC**
- 15 kinds of server software: Paper, Purpur, Fabric, NeoForge, Forge, Pumpkin, Vanilla and more
- Start from a Modrinth modpack, one of your instances or a singleplayer world
- Bedrock players (phones, consoles) can join with one switch
- Console, content, files, backups, analytics and settings, all in the app
- Servers can keep running in the tray after you close the window

## Making a server

Open **Hosting**, press **Add server** and pick **Host on this PC**. First choose what you want to run. The four big options cover most people:

- **Paper** for plugins
- **Fabric** for mods
- **NeoForge** for big modpacks
- **Vanilla** for plain Minecraft

**More server software** has the rest, like Purpur, Folia, Forge, Quilt, Velocity, the mods-and-plugins servers and Pumpkin.

![Picking the server software for a new server on this PC.](./host-setup.webp)

You can also start **from a modpack**, which opens the normal Browse page so you can pick any Modrinth modpack, or **from one of your instances**, which copies its mods and version so the server matches what you already play. Want to keep building in a singleplayer world with friends? Copy it in as the server's world.

Then pick the Minecraft version, the memory and who can join, and press **Create**. Sylvite downloads the server and the right Java in the background, and you can follow along in the downloads menu at the top.

## Your server

Servers on this PC open in the same pages as other hosted servers: the live console, the content browser, files, backups and analytics.

The line under the server's name shows the addresses to join with. Click one to copy it:

- **This PC**: for playing on the same computer
- **Home network**: for friends on the same Wi-Fi
- **Bedrock**: for phones and consoles, if it's turned on

![A server running on this PC, with its join addresses and the live console.](./server-page.webp)

The **⋮** menu next to the Play button opens the server's folder, its mods or plugins folder and its logs, and copies the join address.

## Bedrock players

Turn on **Let Bedrock players join** when creating the server, or later in its settings, and people on phones, consoles and Windows Bedrock can join too. Sylvite adds Geyser and Floodgate for you and marks them **Added by Sylvite** in the Content tab. Pumpkin has Bedrock built in, so it uses that instead.

## Settings made for your PC

The **Server** tab in the server's settings has everything for running it here:

- who can join and which port it uses
- Java version, memory and extra start options
- start the server when your PC starts, restart it after a crash or every day, and stop it when nobody is online
- start a new world, or replace it with one of your singleplayer worlds

The **Players** tab keeps the whitelist, operators and banned players.

## Closing Sylvite

If a server is still running when you close Sylvite, it asks what to do. **Keep running** keeps the server online in the tray by the clock, so your friends can keep playing. **Stop and close** saves the world and stops it. Tick **Don't ask me again** to skip the question, and change your mind later in **Settings → Behavior**.

![Closing Sylvite while a server is running.](./close-popup.webp)

## Pumpkin

Pumpkin is a server written from scratch in Rust, made to be very fast. It has its own plugins, which you can upload in the Content tab. Paper and Spigot plugins can be uploaded too: Sylvite then adds PatchBukkit, an early add-on from Pumpkin's team that tries to run them. Simple plugins may work, but most probably won't yet, so for lots of plugins Paper or Purpur is still the safer pick.

## Good to know

- Each server has its own folder, named after it, and its own Java, so servers never mix with your instances or with each other.
- The setup has a **Storage** step: pick where the server is kept, for example on a second disk, and turn on automatic backups with their own location. Move them later from the **General** and **Backups** tabs of the server's settings.
- Give a server a **storage limit** in its General settings. The overview shows how much of it is used and you get a notification when it's full. Turn on **Stop the server when it's full** to enforce it.
- You can run several servers at once. Each one gets its own port, and if two clash, the one you start second moves to a free port by itself.
- Friends outside your home network need your router to forward the server's port. Sylvite doesn't do that for you yet.
- Your PC has to stay on for people to play. Servers use real memory, so give them only what they need.

## Also new in this update

- **Archive instances.** Right-click an instance, select a few, or open its settings and choose **Archive**. Sylvite packs it into one compact file next to your other archived instances. Mods and files that appear in more than one instance are kept only once, and nothing is lost: **Restore** brings the instance back exactly as it was. Filter the library by **Archived** to find them, and see how much space they saved under **Settings → Storage**.
- **Add a server you already have.** In the setup, **Add an existing server** points Sylvite at a server folder on your PC and fills in what it can recognise.
- **Tidier console.** Lines that only differ in their numbers, like a download counting up, fold into one line with a **+N** you can click to see the rest.
- **Faster to open.** Sylvite no longer copies its whole database when you switch between it and the Modrinth app, the Play tab shows up straight away, and its numbers and the Storage page show what they knew last while the rest loads.

Thanks for playing, and let us know what you think!
