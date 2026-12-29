## Serial devices

The emulated console has one serial port.
The link cable, Four Player Adapter, printer and Mobile Adapter GB use that port.
Select one device at a time.

On desktop, open **Tools → Peripherals**.
On Android, open **Settings → Peripherals → Serial device**.
To use save states, disconnect the accessory and cancel pending connections.
You can still save in the game while an accessory is connected.

### Network link cable

The two-player cable connects two instances on desktop or Android.
It uses the [BGB 1.4 protocol](https://bgb.bircd.org/bgblink.html).
Either game can supply the serial clock.

**Caution.** Use a trusted network. The connection has no encryption or password.
The first client to connect takes the available place.

1. Open a compatible game on each device.
2. Select **Link Cable (Network)** on desktop or **Link cable** on Android.
3. On one device, select **Listen**.
4. On the other device, enter the listener's local IP address and TCP port.
5. Select **Connect**.
6. Resume both games.
7. Select the multiplayer mode in each game.

The default TCP port is 5000.
For two players on the same computer, use `127.0.0.1`.
To keep both saves, use a separate ROM folder for each player.
For different devices, use the network address of the listener.

**Partner paused** means the other player must resume.
To keep your game paused independently on desktop, press **P**.
A delayed reply can stop the picture temporarily. The menus remain available.

**Disconnect** ends the session.
**Stop listening** and **Cancel connection** stop pending requests.
Closing, replacing or restarting the game also disconnects the cable.

### Four Player Adapter

The [DMG-07](DMG07.md) connects up to four Game Boys.
Each player needs a copy of a game that supports this adapter.
For a two-player game that requires a link cable, use [Network link cable](#network-link-cable).

**Caution.** Use a trusted network. Anyone who can reach the port can join the lobby.
The connection has no encryption.

1. Open the game on all devices.
2. Select **Four Player Adapter** in **Peripherals**.
3. Select **Host room** on one device.
4. Give the other players the host’s local IP address and TCP port.
5. On each other device, enter the address and port.
6. Select **Join room**.
7. Resume all games.
8. Select the multiplayer mode in each game.
9. Start the match after all players join.

The default TCP port is 5001. The host is Player 1.
On desktop, select **Copy IP address** to see the private IPv4 addresses.
Android shows these addresses under the player list.
If the host has several addresses, use the address for your shared network.

| Lobby status | Meaning |
| --- | --- |
| Open | A player can join at this port. |
| Connected | A player joined. The game has yet to answer the adapter. |
| Ready | The game answered the adapter. |
| Paused | This player must resume before play can continue. |
| Playing | The game is exchanging data with the other games. |
| Empty | The port is unused. New players must wait for the lobby. |

A slow connection can delay all the consoles.
To leave, select **Leave room**. The host can select **Close room** to disconnect everyone.
Restarting a game also disconnects that console.

### Game Boy Printer

On desktop, select **Game Boy Printer** in **Peripherals**.
On Android, open **Print gallery** and turn on **Game Boy Printer**.

1. Use the print command in the game.
2. Wait until the game finishes printing.
3. Open **Print gallery** to view the picture.

In the [demo ROM](../get/#cloudrise), press **B** on the title screen for free flight.
Press **A** to print the view. After the last route, press **A** to print your score.

The printer produces a 160-pixel-wide image.
It joins adjoining parts if the game leaves no gap.
The image excludes blank paper feeds. Density affects the gray levels.
The motor timing is approximate.

A roll holds up to 4,608 rows.
A reset, game change or disconnection starts another roll.
A print can grow as the game sends more data.

### Print gallery

On desktop, select **Tools → Print Gallery** or click **Printer** in the status bar.
On Android, open the gallery from the library or the pause menu.
The gallery stays available without a game.

| Action | Desktop | Android |
| --- | --- | --- |
| Browse | Arrow keys | Tap a thumbnail |
| Mark a favorite | **Favorite** | Heart |
| Save a PNG | **Export PNG** | **Save image** |
| Copy a picture | **Copy image** | **Copy** |
| Send a picture | Export a file | **Share** |

**Caution.** Deleting a print also deletes its PNG from the gallery.
Export a copy first if you need it elsewhere.

The desktop gallery uses the **Print folder** in **Peripherals**.
Removing a game from the Android library keeps the prints.
Export the pictures before you uninstall the Android app or clear its data.

### Mobile Adapter GB

This accessory connected a Game Boy to a mobile phone in Japan.
Some games used a direct call. Others used Nintendo's Mobile System GB service.
See [the hardware photo, cable types and REON projects](../technical/#mobile-adapter-gb).

vibeEmu uses [libmobile](https://github.com/REONTeam/libmobile) and the device's internet connection.
You need a compatible game and a service for the selected function.
For ordinary link cable play, use [Network link cable](#network-link-cable).

1. Select **Mobile Adapter** on desktop or **Mobile Adapter GB** on Android.
2. Enter the settings from the service operator.
3. Select **Apply and reconnect** on desktop or **Apply adapter settings** on Android.
4. Start the mobile function in the game.

| Setting | Meaning |
| --- | --- |
| Device color | Adapter model that the game detects. |
| Metering | Billing mode that the adapter reports to the game. |
| Primary and secondary DNS | Numeric address of a name server. The default port is 53. |
| P2P port | Listening port for a direct call. The default is 1027. |
| Relay | Address of a relay for calls. The default port is 31227. |

For a custom port, use `192.0.2.1:31227` for IPv4 or `[2001:db8::1]:31227` for IPv6.
These addresses illustrate the format.
Clear the field to remove an override.

The game initializes the adapter before a phone number appears.
The adapter pauses with the console and remains connected through a reset.
It supports TCP, DNS over UDP, direct calls and relays.
It cannot open a general UDP connection.
