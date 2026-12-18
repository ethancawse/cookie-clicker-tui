'use strict';

const { renderGarden } = require('./garden');
const { renderMarket } = require('./market');
const { renderPantheon } = require('./pantheon');
const { renderGrimoire } = require('./grimoire');

function renderMinigame(screen, state, buildingObj, rect) {
  if (!buildingObj || !buildingObj.minigame) return;
  if (buildingObj.name === 'Farm') return renderGarden(screen, state, buildingObj, rect);
  if (buildingObj.name === 'Bank') return renderMarket(screen, state, buildingObj, rect);
  if (buildingObj.name === 'Temple') return renderPantheon(screen, state, buildingObj, rect);
  if (buildingObj.name === 'Wizard tower') return renderGrimoire(screen, state, buildingObj, rect);
}

module.exports = { renderMinigame };
