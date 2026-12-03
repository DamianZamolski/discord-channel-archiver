# The bot runs as Administrator

Discord's channel list silently omits every channel the bot cannot view, and a per-channel overwrite can strip the bot of a single permission it needs (reading thread history, moving the channel). Either way the archiver fails without an error: hidden watched channels are never archived, category child counts come up short, an archived channel that became hidden looks deleted so its record is dropped and it never comes back, and missing thread history makes an active channel look inactive. We grant the bot `ADMINISTRATOR`, which no overwrite can restrict, so it sees and can move every channel; every run checks the bot still holds it and stops with an error before planning if not.

## Considered Options

- **Least privilege with explicit allow overwrites** for the bot on private categories and unsynced channels: every forgotten overwrite is a silent miss the bot cannot detect.
- **Giving the bot an existing role that private channels already admit**: only as reliable as the server's habit of using that role.
- **Hidden channels deliberately out of reach**: needs telling a deleted channel (`404`, `10003`) from a hidden one (`403`, `50001`) before dropping a record, and relies on the full-category error because counts are short.

## Consequences

- A leaked token gives full control of the server, not only of its channels. The token lives only on the VM (mode `600`, a user without sudo). The least-privilege set could already read and delete every channel the bot sees.
- Channels hidden from `@everyone` are watched channels like any other. Channels the archiver must leave alone go into the excluded channel and category lists.
- The code has no handling for hidden channels or partial permissions. Moving back to least privilege means adding it.
