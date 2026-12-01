"use strict";

// The add dialog uses writable destinations from the save separately from catalog
// definitions. An archive entry alone says nothing about ownership or placement.
const AddSearch = (() => {
    const supplies = new Set(["Food","Drinks","Drugs","Tools","Hunting loot","Commodities","Fishing gear","Pocket consumables","Pocket items","World pickups","Satchel items"]);
    const collectibles = new Set(["Library book swaps","Cocaine flamingos","Basketball hoops","Street art","Gold doubloons","Luxury watches","Collectible cards","Books","Magazines","Wyman’s cars","Magazine styles"]);
    function categoryOf(item) {
        const s=item.section;
        if(s==="Vehicles") return "Vehicles";
        if(s==="Outfits") return "Outfits";
        if(item.domain==="wardrobe" || item.domain==="hat-photo-reference") return "Clothing";
        if(supplies.has(s)) return "Supplies and tools";
        if(s.startsWith("Ammunition")) return "Ammunition";
        if(item.domain==="component") return "Attachments";
        if(s.startsWith("Weapon")) return "Weapons and equipment";
        if(s.startsWith("Vehicle ") || s==="Garages") return "Vehicle parts and storage";
        if(s==="Cheats" || s==="Trophies") return s;
        if(collectibles.has(s) || s==="Collectibles" || s.endsWith("tracking keys")) return "Collectibles";
        return "Other items and data";
    }
    function buildIndex(normalize) {
        const aliases=new Map(), catalog=[], categories=new Set();
        for(const item of [...ITEM_CATALOG,...PROGRESS_CATALOG,...(window.HAT_PHOTO_REFERENCES || [])]){
            const category=categoryOf(item);
            const names=[item.name,item.internal,...(item.aliases || [])].filter(Boolean);
            if(item.id) {
                const list=aliases.get(item.id) || [];
                list.push(...names);aliases.set(item.id,list);
            }
            const search=normalize([...names, item.id && "0x"+item.id,item.section,category].filter(Boolean).join(" "));
            catalog.push({item,category,search});
            categories.add(category);
        }
        return {aliases,catalog,categories};
    }
    function itemId(field) {
        if(/^knife-[01]$/.test(field.key)) return "6b992eee";
        if(/^es9-jason-part-[01]$/.test(field.key)) return "fdd8b912";
        return field.key.match(/(?:^|-)([0-9a-f]{8})$/)?.[1];
    }
    function inventoryInfo(slot) {
        return (slot.inventories || []).map(inv=>({
            indexed:inv.indexed_items || {}, wardrobe:new Set(inv.wardrobe_kits || []),
            gear:new Set((inv.gear || []).map(g=>g.id)),
            parts:new Set((inv.gear || []).flatMap(g=>(g.parts || []).map(part=>part.id)))
        }));
    }
    function observation(item,category,inv) {
        if(!item.id || !inv) return "";
        if(item.domain==="wardrobe" && inv.wardrobe.has(item.id)) return "Owned garment";
        if((category==="Weapons and equipment" || category==="Supplies and tools") && inv.gear.has(item.id)) return "Saved equipment";
        if((category==="Attachments" || item.section==="Weapon kits") && inv.parts.has(item.id)) return "Saved on equipment";
        if(item.inventory && inv.indexed[item.id]>0){
            const n=inv.indexed[item.id];
            return n+" indexed inventory record"+(n===1?"":"s");
        }
        return "";
    }
    function detail(item,category) {
        if(item.domain==="outfit") return "Open the outfit to see its pieces and available wardrobe actions.";
        if(item.domain==="hat-photo-reference") return "Shop photo. Its saved wardrobe item ID has not been matched.";
        if(category==="Collectibles") return "Open the catalog entry to inspect any matching discovery or progress records.";
        if(category==="Cheats") return "Open the catalog entry for the cheat and any matching reward trackers.";
        if(category==="Trophies") return "Open the catalog entry for this trophy and its available progress controls.";
        return "No direct Add action for this entry in the selected destination.";
    }
    return {buildIndex,itemId,inventoryInfo,observation,detail};
})();
