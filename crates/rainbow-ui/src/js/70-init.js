// Boot: sync save state, wire the feed, restore position, mark the open story read.

syncSaved();
initInfiniteFeed();
initAutoHide();
observeSeenCards();
restoreFeedPosition();
var __pageStory=storyIdFromPath();
if(__pageStory)postJson('/api/read',{story_id:__pageStory}).catch(function(){});