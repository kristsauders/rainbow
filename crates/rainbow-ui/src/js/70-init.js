// Boot: sync save state, wire the feed, restore position, mark the open story read.

syncSaved();
initInfiniteFeed();
initAutoHide();
observeSeenCards();
restoreFeedPosition();
var __pageStory=storyIdFromPath();
// Only a story page that renders the local reader actions (save/listen)
// is marked read on open. The cloud story page renders neither, and the
// read-only cloud surface never calls the local /api/read endpoint.
if(__pageStory&&document.querySelector('button[data-action="save"],button[data-action="story-listen"]'))postJson('/api/read',{story_id:__pageStory}).catch(function(){});