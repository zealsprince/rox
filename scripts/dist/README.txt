                              ##
                              #####
               #             ### ####
          ######            ###     ###
        ####  ##          ###         ###
      ###    ###   ###  ####           ###
    ###      ############               ###
    ##        ##                         ##
   ##                                    ##
   ##                                    ##
   ##                                   ###
   ###                                 ###
    ##                                ###
    ###                             ###
     ###                          ###
      ###                       ###
        ###                  ####
         ###               ###
           ###           ###
             ###      ####
               #### ####
                 ###

                 rox

============================================================================

A desktop music player for large, carefully tagged local libraries.
https://rox.music and https://github.com/zealsprince/rox have screenshots
and the docs.

============================================================================


Running
-------

Linux: run ./rox from this folder. For a menu entry, edit the Exec= lines
in rox.desktop to the binary's full path, copy it to
~/.local/share/applications/, and copy rox.svg to
~/.local/share/icons/hicolor/scalable/apps/. For rox to open .roxw, .roxo,
.roxp and .roxr files, also copy com.zealsprince.rox.xml to
~/.local/share/mime/packages/ and run
update-mime-database ~/.local/share/mime.

Windows: run rox.exe. If SmartScreen objects, choose More info, then Run
anyway. The releases page has a -setup.exe installer for a Start menu
entry and in-place upgrades.

rox updates itself when its folder is writable, after verifying the
release's checksum. Otherwise it tells you about new releases.


Command line
------------

rox <files or folders>   Play them now. A folder expands to the audio
                         files directly inside it.
rox <file>               Open a .roxw, .roxo, .roxp or .roxr, as a
                         double-click does.
--enqueue / -e           Append the files to the queue instead.
--new-instance           Start a second rox on the same data directory.
                         Without it, files go to the rox already running.
--portable               Keep all data in a rox-data folder beside the
                         executable for this run.

To stay portable, put an empty file named "portable" next to the
executable, or turn on Settings > Application > Portable Mode.


Control socket and MCP
----------------------

rox listens on a local control socket that scripts can use to read the
library and drive playback. Settings > Application > Control Socket shows
its path. The protocol:
https://github.com/zealsprince/rox/blob/main/README_IPC.md

rox-mcp in this folder is an MCP server that proxies the socket. Turn on
Enable AI Features under Settings > Application and Enable MCP Server
under Settings > MCP, which shows the config snippet for your client.
Let MCP Clients Use Plugins, also on Settings > MCP, lets it browse
plugins and run their actions. Details:
https://github.com/zealsprince/rox/blob/main/README_MCP.md


Plugins and renderers
---------------------

A plugin (.roxp) adds a music source, or lyrics, tag and artist lookups.
Turn on Enable Plugins at the top of Settings > Plugins, press Install,
pick the file, then switch it on and confirm its card. A renderer (.roxr)
draws a picture in a Renderer panel, on a canvas or behind the panels.
Install it from Settings > Renderers and switch it on the same way.

On Linux both run in a sandbox unless their card says they run with your
permissions. On macOS and Windows there's no sandbox yet.

Writing one:
https://github.com/zealsprince/rox/blob/main/README_PLUGINS.md
https://github.com/zealsprince/rox/blob/main/README_RENDERERS.md


License
-------

AGPL-3.0. The LICENSE file is in this folder, and the source is at
https://github.com/zealsprince/rox.
