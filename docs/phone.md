# The pages on the phone

The board serves its own pages. What hangs on the wall, when, and with which settings is decided there, on any phone or computer in the network at home. No account and no app are needed.

## Signing in

1. Hold the first button on the frame for about a second. The panel shows a square code, eight digits and its address. A panel without buttons shows all this by itself for a minute after the board was switched on. You can also open the address and press "Show the code on the panel".
2. Point the camera of the phone at the square code and press "Sign in". On a computer, open the address that stands beside the code and type the digits.

A code lets in once. It counts for 10 minutes, or as long as its picture stands if there is no plugin to show, as before the first setup. Five wrong tries end it for the device that made them, twenty end it for all. While the panel is missing, for example because it sits loose on its pins, no new phone can sign in; one that is signed in says what to do.

A phone or computer signs in once and stays signed in for 400 days after its last visit. **Settings, Phones and computers** lists them all. There you sign out yourself, remove one of them, or press "Remove all but this one".

## Notes, tasks and photos

These three plugins are filled on their pages, under **Plugins**.

- **Note.** What you send is on the panel at once, for an hour or until someone presses "Got it" on the frame, which also erases it. Next, another plugin or "Back to the schedule" end it earlier; then it stays among the plugins, and after a loss of power it goes on for the time that was left. Switch off "Show it as soon as it is sent" to let it wait for its turn. A note has at most 160 characters, and the shorter it is, the larger the letters. The panel draws no emoji.
- **Tasks.** The first task is written large. "Done" on the frame ticks it off, "Put off" moves it to the end. On the phone a tick is saved at once, everything else with Save. Several people can write at the same time: what one adds or ticks off is not lost when another saves; only if two change the text of the same task, the later one counts. A list has at most 50 open tasks and remembers the last 20 that are done. On a Zero W or another board of the first generation there is no Tasks, because it needs a script.
- **Photos.** Choose as many as you like, up to 50 for each plugin of this kind. The phone turns them upright, makes them smaller and leaves out what the camera has written into them, such as the place, before it sends them. Only that smaller copy is on the board. A photo fills the panel if at most a quarter of it is cut off, and otherwise is shown whole; a tap on it lets you choose, or move and scale it in the frame yourself. They change once a day, every hour or every three hours, or only by the button.

JPEG and PNG work everywhere, a HEIC file only in a browser that can read it; otherwise the page says so. Adding photos is the one thing that needs JavaScript.

What you write and the photos stay on the memory card of the board. Nothing of it is sent anywhere, or written into the log. Deleting a plugin deletes them too.

## Calendars

All calendars are one list, at most 20, which Calendar, Today and other plugins with events share. Each of them chooses which it shows. **Connect a calendar** on the page of such a plugin adds one. There are four ways:

- **A link** in the iCal format. The page says where Apple, Google and Outlook have it.
- **A name and a password,** for services with CalDAV such as iCloud, Nextcloud, Fastmail, Synology and Radicale. The panel signs in, shows the calendars that it finds, and you tick those that you want. It only reads them. Make a password only for the panel if the service offers it; iCloud takes no other. On the page of one of these calendars, "Sign in again" changes the choice or the password. With the last calendar of a sign-in, the board deletes its password. An old kind of sign-in called Digest does not work.
- **A file** that ends in `.ics`, at most 8 MB. The board keeps it and shows its events. It does not update itself: "Take a newer file" on the page of the calendar puts another one in its place.
- **Holidays** of a country, where there are any also those of a region and school holidays. They come by themselves each year.

A server at home may have an address with `http://`, but then the password goes through your network without encryption. With `https://` and a certificate of its own, the page shows the fingerprint first, as for [plugins](#plugins-by-other-people): compare it and press the button to trust it. Until then the server gets neither the name nor the password. This works only for an address at home, not for a name of the internet. A server on the board itself cannot be asked.

## Plugins by other people

**From the list.** Under **Plugins**, **More plugins** stands the list of those that the makers of Inkberry have looked through, with a search and categories. You find the same ones, with larger pictures, [on GitHub](https://github.com/v-murygin/inkberry-plugins).

1. Each card shows a picture, the name, the author and one sentence. It says what the plugin may do, such as which sites it asks, and whether it needs a key.
2. Press **Install**. The panel loads the plugin. You can leave the page meanwhile.
3. Choose its look and its hours and add it, as every other plugin.

If a plugin reaches a device in your home or an address that you enter, a page comes first on which you allow exactly that with a tick, because some devices do something as soon as they are asked. There you press **Install** once more.

"Looked through" means that people have read this version, and the panel installs only the files that they have read. It is no promise that the plugin is safe.

**From a link or a file.** Here you give the panel the address of a plugin's page on GitHub, GitLab or Codeberg, or a ZIP file. Before anything is installed, a page shows a picture and everything that the plugin may do: which sites it asks and what they learn, whether it reads your calendars or knows your place, and whether it reaches a device in your home. Nobody has read these plugins. They too can do only what stands there.

**A new version** is offered at the plugin, and installed only when you press the button. If it wants to do more than before, that stands first. The page also says whether the makers have looked through this version. Settings, hours, photos and what you have written stay. A plugin from a file, or from a link to one fixed version, does not look for new ones.

**Update or delete** at a plugin leads to the page that says where it comes from. "Delete this plugin" there removes it with all its copies, their settings, photos and texts. On the page of one copy, the same button removes only that copy, and the plugin stays installed.

If the makers advise against a plugin that you have, it gets a mark that says why. It goes on until you delete it.

The panel keeps at most 40 plugins by others. A plugin with a program of its own does not run on a Zero W or another board of the first generation.

**A key for a service.** Some plugins need a key, a token or a password of yours. You get it from the service, and paste it on the page of the plugin. It is not shown again: the page says only whether there is one, and you can replace or remove it. The plugin can send it to every site that stands on its page, so give it only a key for the service that it is about, and one that may only read, if there is a choice. If you change the address of the service or device on that page to another one, the key is removed, so that nobody can have it sent elsewhere: enter it again.

**A device with a certificate of its own.** Devices at home such as Proxmox or a NAS make the certificate for `https` themselves, so nobody vouches for them. Enter their address with `https://` in front, and as a number like `192.168.1.20` or a name for home like `nas` or `nas.local`: with a name of the internet such a certificate is never accepted. The page of the plugin then shows the fingerprint of the certificate: compare it with the one that the device shows, in Proxmox under the node, **System**, **Certificates**, `pveproxy-ssl.pem` or, if that is not there, `pve-ssl.pem`, and press the button to trust it. If they differ, or you do not find it, do not press. Until then the panel sends the device nothing, not even the key. If the certificate changes later, the page asks again. If you enter another address, the panel forgets the device.

## Switch the board off

At the foot of **Settings** stand "Restart the board" and "Switch the board off". The panel finishes its picture first, and keeps it without power. To switch the board on again, pull out its plug and put it back in. In the first five minutes after a start both buttons are refused, so that nobody with a stolen sign-in can keep the board off: in that time you can remove that phone. The buttons are there only if the installer has set Inkberry up.

## Update Inkberry

**Settings, About** says when there is a new version. "Update" fetches and starts it, which takes about five minutes. Do not pull out the plug meanwhile. Settings, photos and signed-in phones stay. If the new version does not keep running, the one before comes back by itself, and the page says so. Nothing is updated before somebody presses the button.

While the panel is missing there is no button, because the board could not tell whether the new version works. The button is there only if the installer has set Inkberry up. The line for [an update at a computer](install.md#update) stands on the page as well.

## If the address has changed

The router may give the board another address, and a saved page then leads nowhere. Hold the first button: the panel shows the present one. A panel without buttons shows a new one by itself for a minute, but at most once an hour; to see it again, switch the board off and on, [not while the panel flashes](install.md#when-something-fails). The phone signs in again there, because a browser keeps a sign-in for each address by itself. The name beside the address, like `inkberry.local`, stays the same, but not every phone finds it.

Under names that the board does not know as its own, it shows no pages. This keeps other websites from reaching it through your browser.

**If the Wi-Fi has a new name or password,** for example after a new router, the panel says that it has no network. Give the Wi-Fi the old name and password in the router, and the board comes back by itself. If you want to keep the new ones, connect a screen and a keyboard to the board and enter them with `sudo raspi-config`, System Options, Wireless LAN. A Zero 2 W needs a Wi-Fi with 2.4 GHz.

## What to know about safety

- **An AI assistant that you let in with a code is a signed-in computer.** It can change everything, like you, and its maker gets what it reads: your notes, tasks, the next events of your calendars, the photos that it looks at, and the picture on the panel. It stands with "(AI)" among the phones and computers, where you can remove it. It asks before it installs, deletes or switches off because [its skill](control.md#with-an-ai-assistant) tells it so, and not because the board stops it. The [addresses made for programs](control.md#from-a-program-of-your-own) never give out saved keys, the links, names and passwords of calendars, nor the picture with the sign-in code.
- **Traffic at home is not encrypted.** The pages come over HTTP, because no public authority certifies an address at home. Whoever listens in your Wi-Fi can read what is sent, also the link of a calendar, a password or a key while you enter it, and can take over the sign-in of a phone. "Remove all but this one" ends every such sign-in except your own; to end that one too, sign out and come in with a new code.
- Whoever is signed in can change everything, switch the board off and update Inkberry. There are no guests with fewer rights.
- The sign-in is a cookie, and a cookie does not tell the ports of an address apart. Other programs on the same board, on another port, get it too when you open them. Run only such programs beside Inkberry that you trust.
- A password for calendars goes only to the service whose address you have typed. If you change that address to another one, enter the password again. iCloud alone leads to other addresses, and only to those that end in `icloud.com`.
- Do not make the pages reachable from the internet. They are made for a network at home.
- Links of calendars, passwords for them and keys for plugins are kept on the board and never shown again. They are not encrypted there: whoever has the board's memory card, or is root on the board, has them too. An address that you enter for a plugin is an ordinary setting, which everybody who is signed in can read.

## Whom the board asks

| When | Whom | What it learns |
|---|---|---|
| a plugin with weather is in use | Open-Meteo | the coordinates of your place |
| Weather is in use, for its page about the air | the service for the air of Open-Meteo, at an address of its own | the same |
| you search for a town | Open-Meteo | what you have typed |
| you connect a calendar by its link | the address in its link | nothing more than the link |
| you sign in for calendars | the address that you have typed, and for iCloud others below `icloud.com` | your name and password there, and which days the panel shows |
| you choose holidays | [OpenHolidays](https://www.openholidaysapi.org/), and [Nager.Date](https://nagerholidays.com/) for countries that it does not have | the country, the region if you want its school holidays, and the days or the year |
| a plugin has a source of its own | that address | what its author has written into it, perhaps settings of yours or a key |
| a plugin has a script that asks | the sites that its page names, and the addresses that you have entered for it | whatever the script sends: it can be all settings of this plugin with its keys, the language, units, country, time zone and size of the panel. It knows your place only from a field for a town, in which the page proposes the town of your panel and you can write another. It does not know your calendars, photos and what you have written |
| you check a link, or install or update a plugin by somebody else | GitHub, GitLab or Codeberg, wherever it lies. Those of the list are on GitHub | which plugin you want |
| you open **Plugins**, about once a day; again after an hour if nobody has answered | GitHub for the list "More plugins", which comes from [inkberry-plugins](https://github.com/v-murygin/inkberry-plugins/tree/catalog), and the host of every plugin that you have installed by its link | that someone looks for plugins, or for a new version of this one. A program built without the address of the list asks only for the second |
| you press "Look for a new version" or "Try again" there | the same, at most once a minute | the same |
| you see a plugin of the list for the first time | GitHub, for its picture | which part of the list you look at |
| you press "Find my place" | [GeoJS](https://www.geojs.io/) | the internet address of your home, from which it tells the town. What it finds is only a proposal |
| you open **Settings, About** | GitHub, at most once a day | that someone looks for a newer version. A program built without the address of its project asks nobody |
| you press **Update** there | GitHub | that this home installs the new version |

As with every request, each of them also sees the internet address of your home. The phone itself asks only the board. If a program does something of this for you, such as an AI assistant, the board asks the same.

## Without script, without the internet

Every page works without script, except for adding photos; only comfort is missing, such as dragging the hours of a plugin. Without the internet the pages stay as they are, and the panel goes on with the data that it has. Plugins can then be deleted, and installed from a file. A change that does not reach the board is not lost: the page keeps what you have typed and says that it is not saved.
