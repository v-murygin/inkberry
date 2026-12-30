# The pages on the phone

The board serves its own pages. What hangs on the wall, when, and with which settings is decided there, on any phone or computer in the network at home. No account and no app are needed.

## Signing in

1. Hold the first button on the frame for about a second. The panel shows a square code, eight digits and its address. On a panel without buttons, open the address and press "Show the code on the panel".
2. Point the camera of the phone at the square code and press "Sign in". On a computer, open the address that stands beside the code and type the digits.

A code lets in once. It counts for 10 minutes, or as long as its picture stands if the panel shows it by itself, as before the first setup. Five wrong tries end it for the device that made them, twenty end it for all.

A phone or computer signs in once and stays signed in for 400 days after its last visit. **Settings, Phones and computers** lists them all. There you sign out yourself, remove one of them, or press "Remove all but this one".

## If the address has changed

The router may give the board another address, and a saved page then leads nowhere. Hold the first button: the panel shows the present one. The phone signs in again there, because a browser keeps a sign-in for each address by itself. The name beside the address, like `inkberry.local`, stays the same, but not every phone finds it.

Under names that the board does not know as its own, it shows no pages. This keeps other websites from reaching it through your browser.

## What to know about safety

- **Traffic at home is not encrypted.** The pages come over HTTP, because no public authority certifies an address at home. Whoever listens in your Wi-Fi can read what is sent, also the link of a calendar while you paste it, and can take over the sign-in of a phone. "Remove all but this one" ends every such sign-in except your own; to end that one too, sign out and come in with a new code.
- Whoever is signed in can change everything. There are no guests with fewer rights.
- The sign-in is a cookie, and a cookie does not tell the ports of an address apart. Other programs on the same board, on another port, get it too when you open them. Run only such programs beside Inkberry that you trust.
- Do not make the pages reachable from the internet. They are made for a network at home.
- Links of calendars are kept on the board and never shown again. Whoever has the board's memory card has them too.

## Whom the board asks

| When | Whom | What it learns |
|---|---|---|
| a plugin with weather is in use | Open-Meteo | the coordinates of your place |
| you search for a town | Open-Meteo | what you have typed |
| you connect a calendar | the address in its link | nothing more than the link |
| a plugin has a source of its own | that address | what its author has written into it, perhaps settings of yours |
| you press "Find my place" | [GeoJS](https://www.geojs.io/) | the internet address of your home, from which it tells the town. What it finds is only a proposal |
| you open **Settings, About** | GitHub, at most once a day | that someone looks for a newer version. A program built without the address of its project asks nobody |

As with every request, each of them also sees the internet address of your home. The phone itself asks only the board.

## Without script, without the internet

Every page works without script; only comfort is missing, such as dragging the hours of a plugin. Without the internet the pages stay as they are, and the panel goes on with the data that it has. A change that does not reach the board is not lost: the page keeps what you have typed and says that it is not saved.
