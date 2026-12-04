# Channel Archiving

Keeping a single Discord server tidy by moving channels nobody writes in into an archive, and bringing them back when someone does.

## Language

### Channels and categories

**Category**:
A Discord channel category: a named group of channels in the server's channel list.
_Avoid_: Section, folder, group

**Watched channel**:
A text or announcement channel that the archiver considers. Forum, voice and stage channels are never watched.
_Avoid_: Tracked channel

**Excluded channel**:
A channel the archiver never moves, either listed directly or because it sits in an excluded category.
_Avoid_: Ignored channel, whitelisted channel

**Archive category**:
One of the categories configured to receive archived channels, filled in configured order.
_Avoid_: Archive section, archive folder

### Activity

**Last activity**:
The time of the newest message in a channel or in any of its threads; the channel's creation time when it has no messages.
_Avoid_: Last message, last seen

**Inactivity period**:
The configured length of time after which a channel without activity counts as inactive.
_Avoid_: Timeout, threshold, TTL

**Inactive channel**:
A watched channel whose last activity is older than the inactivity period.
_Avoid_: Dead channel, stale channel

### Lifecycle

**Archiving**:
Moving an inactive channel from its origin category into an archive category.
_Avoid_: Hiding, closing

**Origin category**:
The category a channel sat in right before it was archived, or none if it sat outside any category.
_Avoid_: Source category, previous parent

**Archive record**:
What the archiver remembers about a channel it archived itself: its origin category and when it was archived. A channel in an archive category without an archive record was put there by hand.
_Avoid_: State, entry, registry

**Restoring**:
Moving an archived channel back to its origin category after someone writes in it.
_Avoid_: Unarchiving, reviving

### Runs

**Run**:
One pass of the archiver over the server: reading its channels, deciding which to archive or restore, and carrying out those moves.
_Avoid_: Job, sweep, execution

**Move**:
Relocating a single channel: one archiving or one restoring.
_Avoid_: Transfer, migration

**Failed move**:
A move Discord refused; the run carries on without it.
_Avoid_: Run error

**Aborted run**:
A run stopped as a whole before carrying out all its moves, for example for lack of access or time.
_Avoid_: Failed run, crashed run

**Report**:
The direct message the archiver sends its user after a run that made a move or needs a human: what it moved, what failed, and why the run stopped. It carries a copy of the archive records, so they outlive the machine the archiver runs on.
_Avoid_: Notification, alert, summary
