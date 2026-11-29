using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using Vintagestory.API.Common;
using Vintagestory.API.Config;
using Vintagestory.API.Datastructures;
using Vintagestory.API.Server;

namespace LateProsequorFix;

// Prosequor wrote these keys onto item stacks and, while it was loaded, added
// them to GlobalConstants.IgnoredStackAttributes. With the mod removed the game
// compares them again, so an item it touched no longer stacks with a plain one
// and a trough refuses it (ItemSlotTrough.getContentConfig compares with the
// same list). The list is every prosequor-prefixed key in the versions this
// server ran (1.0.1-rc.11, 1.1.0); a key that never lands on an item costs
// nothing here.
//
// Two fixes, both server-side (clients fetch required mods from ModDB, and
// this one is not there):
// - The keys go back on the ignore list, so server-side merges treat a stamped
//   stack like a plain one wherever it sits (chests, ground, troughs).
// - Stacks lose the keys: everything in a player's inventories at join and
//   whenever a slot changes, and everything in a container block (firepit,
//   chest, barrel, trough) when a player uses it. The strip reaches into
//   stacks stored inside a stack too, such as a bucket's liquid or a pot's
//   meal. The client checks a trough or a cooking recipe with its own copy of
//   the list, which lacks these keys, so only a clean stack gets past it.
public sealed class LateProsequorFixSystem : ModSystem
{
    static readonly string[] ProsequorKeys =
    [
        "prosequorA", "prosequorAffixes", "prosequorAlert", "prosequorAlertFlags",
        "prosequorAlertTarget", "prosequorBarrelSealer", "prosequorBaseMaxSatiety",
        "prosequorBlockPedigree", "prosequorCareCredits", "prosequorcarry",
        "prosequorCementationPaid", "prosequorCementationWasComplete",
        "prosequorClayXpHighWater", "prosequorClayXpRecipe", "prosequorClimateHalfDelta",
        "prosequorCollectXp", "prosequorCraftBase", "prosequorCreditLang",
        "prosequorDistillBatch", "prosequorDistillLocked", "prosequorEstablishChance",
        "prosequorFarmlandAbsorb", "prosequorFiredBy", "prosequorFirepitLastInteractor",
        "prosequorFriendliness", "prosequorFrozen", "prosequorGrowthTimeMultiplier",
        "prosequorHoeToolModes", "prosequorKilnLastIgniter", "prosequorKilnSessionFirer",
        "prosequorLastStandReadyHours", "prosequorLive", "prosequorMadeBy", "prosequorMods",
        "prosequorMoldPaid", "prosequorMoldPaidL", "prosequorMoldPaidR", "prosequorMoldPourer",
        "prosequorMoldPourerL", "prosequorMoldPourerR", "prosequorOvenLastInteractor",
        "prosequorPedigreeMirror", "prosequorPlayerPlaced", "prosequorplus",
        "prosequorSatietyBonus", "prosequorStatusBody", "prosequorStatusScroll",
        "prosequorThreat", "prosequorthreatflee", "prosequorTraitAttributesApplied",
        "prosequorTraitExtrasFolded", "prosequorTroughContributors", "prosequorU",
        "prosequorUnlock", "prosequorVoxelXpHighWater", "prosequorVoxelXpRecipe",
        "prosequorWaterCredit", "prosequorWateringPrevSeconds",
    ];

    // Player inventories already hooked; a rejoin may hand back the same object.
    readonly ConditionalWeakTable<IInventory, object> hooked = new();
    ICoreServerAPI? sapi;

    public override bool ShouldLoad(EnumAppSide side) => side == EnumAppSide.Server;

    public override void StartPre(ICoreAPI api)
    {
        GlobalConstants.IgnoredStackAttributes = GlobalConstants.IgnoredStackAttributes
            .Union(ProsequorKeys)
            .ToArray();
        api.Logger.Notification(
            "[lateprosequorfix] ignoring {0} prosequor item keys; {1} ignored stack attributes in all",
            ProsequorKeys.Length,
            GlobalConstants.IgnoredStackAttributes.Length);
    }

    public override void StartServerSide(ICoreServerAPI api)
    {
        sapi = api;
        api.Event.PlayerJoin += OnPlayerJoin;
        api.Event.DidUseBlock += OnDidUseBlock;
    }

    void OnPlayerJoin(IServerPlayer player)
    {
        int cleaned = 0;
        foreach (IInventory inventory in player.InventoryManager.Inventories.Values)
        {
            // The creative inventory has no slots on the server; its Count throws.
            if (inventory.ClassName == GlobalConstants.creativeInvClassName)
            {
                continue;
            }

            for (int slotId = 0; slotId < inventory.Count; slotId++)
            {
                if (Strip(inventory[slotId]))
                {
                    cleaned++;
                }
            }

            if (hooked.TryAdd(inventory, new object()))
            {
                IInventory captured = inventory;
                inventory.SlotModified += slotId => Strip(captured[slotId]);
            }
        }

        sapi!.Logger.Notification(
            "[lateprosequorfix] {0} joined; stripped prosequor keys from {1} stack(s)",
            player.PlayerName,
            cleaned);
    }

    void OnDidUseBlock(IServerPlayer player, BlockSelection blockSel)
    {
        if (sapi!.World.BlockAccessor.GetBlockEntity(blockSel.Position) is not IBlockEntityContainer container)
        {
            return;
        }

        IInventory inventory = container.Inventory;
        int cleaned = 0;
        for (int slotId = 0; slotId < inventory.Count; slotId++)
        {
            if (Strip(inventory[slotId]))
            {
                cleaned++;
            }
        }

        if (cleaned > 0)
        {
            sapi.Logger.Notification(
                "[lateprosequorfix] {0} used {1} at {2}; stripped prosequor keys from {3} stack(s)",
                player.PlayerName,
                inventory.ClassName,
                blockSel.Position,
                cleaned);
        }
    }

    // Removes every prosequor key from the slot's stack and the stacks nested
    // in it. MarkDirty sends the clean stack to the client and fires
    // SlotModified again, which finds nothing left and stops.
    static bool Strip(ItemSlot? slot)
    {
        ItemStack? stack = slot?.Itemstack;
        if (stack == null)
        {
            return false;
        }

        bool changed = StripTree(stack.Attributes);
        if (changed)
        {
            slot!.MarkDirty();
        }

        return changed;
    }

    static bool StripTree(ITreeAttribute tree)
    {
        bool changed = false;
        foreach (string key in ProsequorKeys)
        {
            if (tree.HasAttribute(key))
            {
                tree.RemoveAttribute(key);
                changed = true;
            }
        }

        foreach (KeyValuePair<string, IAttribute> entry in tree)
        {
            switch (entry.Value)
            {
                case ITreeAttribute child:
                    changed |= StripTree(child);
                    break;
                case ItemstackAttribute { value: ItemStack nested }:
                    changed |= StripTree(nested.Attributes);
                    break;
            }
        }

        return changed;
    }
}
