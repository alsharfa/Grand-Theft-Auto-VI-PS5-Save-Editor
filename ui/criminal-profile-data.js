// The per-character criminal profile score is stored in the PlayerCharacter native block.
(function (root, factory) {
    const nodeModule = typeof module !== "undefined" && module.exports;
    const api = factory(nodeModule ? require("./story-blocks.js") : root.StoryBlocks);
    if (nodeModule) module.exports = api;
    else root.CriminalProfile = api;
})(typeof globalThis !== "undefined" ? globalThis : this, function (storyBlocks) {
    "use strict";
    const BLOCK_ID = 0x22a87829;
    const BLOCK_KEY = "$0x22a87829";
    const OWNER_KEY = "$0xacec22be";
    const SCORE_KEY = "$0x177caa16";
    const ownerNames = new Map([["0x257e5bac","Jason"], ["0x2fe5af54","Lucia"]]);
    // Observed editor range. The game's numeric tier boundaries are unverified.
    const min = -100, max = 0.25;
    const encoder = new TextEncoder();

    function need(value, message) {
        if (!value) throw Error(message);
        return value;
    }

    function member(object, key) {
        return need(object?.fields?.get(key), "Missing profile field " + key + ".");
    }

    function read(input) {
        const story = storyBlocks.readDirectory(input);
        const block = need(story.blocks.find(b => b.id === BLOCK_ID && b.outer === "$0x7a47cb05"),
            "This story has no supported PlayerCharacter block.");
        // Validate each source block before export. Never serialize these parsed
        // objects: untouched blocks and unknown 64-bit integers retain their bytes.
        for (const item of story.blocks) JSON.parse(item.text);
        const root = storyBlocks.tokenTree(block.text);
        const player = member(member(root, "$0x7a47cb05"), BLOCK_KEY);
        const rows = need(member(player, "$0xdad204f6").elements, "Expected an array of player attribute sets.");
        const fields = {};
        const scores = {Jason:null, Lucia:null};
        const owners = new Set();
        for (const row of rows) {
            let id = member(row, OWNER_KEY);
            if (id.fields) id = member(id, "$data");
            const hash = JSON.parse(block.text.slice(id.begin, id.end));
            need(typeof hash === "string" && /^0x[0-9a-f]{8}$/i.test(hash), "Unrecognized player identifier in this story.");
            const name = ownerNames.get(hash.toLowerCase());
            if (!name) continue;
            need(!owners.has(name), "Duplicate player record for " + name + ".");
            owners.add(name);
            const score = row.fields.get(SCORE_KEY);
            if (!score) continue;
            const token = block.text.slice(score.begin, score.end);
            // Only the observed six-place native scalar spelling is writable.
            need(/^-?(?:0|[1-9][0-9]*)\.[0-9]{6}$/.test(token), "Unsupported score encoding for " + name + ".");
            const value = Number(token);
            need(Number.isFinite(Math.fround(value)), "Non-finite saved score for " + name + ".");
            scores[name] = value;
            fields[name] = score;
        }
        return {story, block, scores, fields};
    }

    function scoreIssue(value) {
        if (!Number.isFinite(value) || value < min || value > max)
            return "Enter a score from " + min + " through +" + max + ".";
        const token = Math.fround(value).toFixed(6);
        return Number(token) === value ? "" : "That value cannot be stored exactly at the game's six-decimal float precision. Try " + token + ".";
    }

    function edit(input, changes) {
        need(changes && typeof changes === "object" && !Array.isArray(changes), "Choose a character score to edit.");
        const {story, block, scores, fields} = read(input);
        const expected = {...scores};
        const edits = [];
        for (const [name, value] of Object.entries(changes)) {
            need(name === "Jason" || name === "Lucia", "Unknown character.");
            const field = need(fields[name], name + " has no saved score in this slot.");
            const issue = scoreIssue(value);
            if (issue) throw Error(issue);
            const token = Math.fround(value).toFixed(6);
            if (value === scores[name]) continue;
            expected[name] = value;
            edits.push([field.begin, field.end, token]);
        }
        if (!edits.length) return Uint8Array.from(input);
        const replacement = storyBlocks.applySpans(block.text, edits);
        const result = storyBlocks.rebuild(story, new Map([[BLOCK_ID, encoder.encode(replacement)]]));
        const checked = read(result);
        need(checked.block.text === replacement && checked.scores.Jason === expected.Jason &&
            checked.scores.Lucia === expected.Lucia, "The profile edit failed score read-back.");
        need(checked.story.blocks.length === story.blocks.length && checked.story.blocks.every((b, i) =>
            b.id === story.blocks[i].id && (b.id === BLOCK_ID || b.text === story.blocks[i].text)),
            "An unrelated story block changed during the profile edit.");
        return result;
    }

    return Object.freeze({min, max, scoreIssue, inspect: input => read(input).scores, edit});
});
