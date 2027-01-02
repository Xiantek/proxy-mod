package com.autominer;

import com.mojang.brigadier.arguments.StringArgumentType;
import com.mojang.brigadier.builder.LiteralArgumentBuilder;
import com.mojang.brigadier.context.CommandContext;
import java.util.Locale;
import net.fabricmc.api.ClientModInitializer;
import net.fabricmc.fabric.api.client.command.v2.ClientCommandRegistrationCallback;
import net.fabricmc.fabric.api.client.command.v2.FabricClientCommandSource;
import net.fabricmc.fabric.api.client.event.lifecycle.v1.ClientTickEvents;
import net.fabricmc.fabric.api.client.keybinding.v1.KeyBindingHelper;
import net.fabricmc.fabric.api.client.networking.v1.ClientPlayConnectionEvents;
import net.fabricmc.fabric.api.client.rendering.v1.hud.HudElementRegistry;
import net.minecraft.block.BarrelBlock;
import net.minecraft.block.Block;
import net.minecraft.block.ChestBlock;
import net.minecraft.registry.tag.BlockTags;
import net.minecraft.block.Blocks;
import net.minecraft.block.BlockState;
import net.minecraft.block.ShulkerBoxBlock;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.option.KeyBinding;
import net.minecraft.client.util.InputUtil;
import net.minecraft.text.Text;
import net.minecraft.util.Identifier;
import net.minecraft.util.hit.BlockHitResult;
import net.minecraft.util.hit.HitResult;
import net.minecraft.util.math.BlockPos;
import org.lwjgl.glfw.GLFW;

import static net.fabricmc.fabric.api.client.command.v2.ClientCommandManager.argument;
import static net.fabricmc.fabric.api.client.command.v2.ClientCommandManager.literal;

public class AutoMinerClient implements ClientModInitializer {
   private static AutoMinerConfig config;
   private static KeyBinding openGuiKey;
   private static KeyBinding toggleKey;
   private static KeyBinding chestKey;
   private static boolean openGuiPending;

   @Override
   public void onInitializeClient() {
      config = AutoMinerConfig.load();
      KeyBinding.Category category = KeyBinding.Category.create(Identifier.of("autominer", "main"));
      openGuiKey = key("open_gui", GLFW.GLFW_KEY_M, category);
      toggleKey = key("toggle", GLFW.GLFW_KEY_K, category);
      chestKey = key("chest", GLFW.GLFW_KEY_UNKNOWN, category);
      ClientCommandRegistrationCallback.EVENT.register((dispatcher, access) -> {
         dispatcher.register(command("autominer"));
         dispatcher.register(command("am"));
      });
      ClientPlayConnectionEvents.DISCONNECT.register((handler, client) -> AutoMinerEngine.onWorldDisconnect(client));
      ClientTickEvents.START_CLIENT_TICK.register(AutoMinerEngine::tickSafetyOnly);
      ClientTickEvents.END_CLIENT_TICK.register(AutoMinerClient::onEndTick);
      HudElementRegistry.addLast(Identifier.of("autominer", "hud"), (ctx, counter) -> Hud.render(ctx));
   }

   private static KeyBinding key(String name, int code, KeyBinding.Category category) {
      return KeyBindingHelper.registerKeyBinding(new KeyBinding("key.autominer." + name, InputUtil.Type.KEYSYM, code, category));
   }

   private static void onEndTick(MinecraftClient client) {
      while (openGuiKey.wasPressed()) {
         openGuiPending = true;
      }

      while (toggleKey.wasPressed()) {
         if (client.currentScreen == null) {
            AutoMinerEngine.toggle(client);
         }
      }

      while (chestKey.wasPressed()) {
         say(client, markChest(client));
      }

      if (openGuiPending && client.currentScreen == null) {
         openGuiPending = false;
         client.setScreen(new AutoMinerScreen());
      }

      AutoMinerEngine.safeTick(client);
      if (AutoMinerEngine.isRunning()) {
         Stats.tick(AutoMinerEngine.getSessionDurationMs(), AutoMinerEngine.getTotalOreItemsCollected(null));
      }
   }

   /** Zapamiętuje skrzynkę pod celownikiem. Zwraca wynik do pokazania graczowi. */
   static String markChest(MinecraftClient client) {
      if (client.world != null && client.crosshairTarget instanceof BlockHitResult hit && hit.getType() == HitResult.Type.BLOCK) {
         BlockPos pos = hit.getBlockPos();
         Block b = client.world.getBlockState(pos).getBlock();
         if (b instanceof ChestBlock || b instanceof BarrelBlock || b instanceof ShulkerBoxBlock) {
            getConfig().setCustomStashChest(pos.getX(), pos.getY(), pos.getZ());
            return "§aZaznaczono skrzynkę: " + pos.getX() + " " + pos.getY() + " " + pos.getZ();
         }
      }

      return "§cNie patrzysz na skrzynkę. Wyceluj w nią z bliska i spróbuj jeszcze raz";
   }

   /** Zapamiętuje blok pod celownikiem jako ścianę sektora. Zwykłej skały nie przyjmuje, bo bot nie miałby gdzie kopać. */
   static String markBarrier(MinecraftClient client) {
      if (client.world == null || client.player == null || !(client.crosshairTarget instanceof BlockHitResult hit) || hit.getType() != HitResult.Type.BLOCK) {
         return "§cNie patrzysz na żaden blok. Wyceluj w ścianę z bliska i spróbuj jeszcze raz";
      }

      BlockState state = client.world.getBlockState(hit.getBlockPos());
      String name = state.getBlock().getName().getString();
      if (state.isIn(BlockTags.PICKAXE_MINEABLE) && state.isIn(BlockTags.OVERWORLD_CARVER_REPLACEABLES)
         || state.isIn(BlockTags.SHOVEL_MINEABLE)
         || state.isOf(Blocks.COBBLESTONE)
         || state.isOf(Blocks.COBBLED_DEEPSLATE)
         || OreType.fromBlock(state.getBlock()) != null) {
         return "§c" + name + " to zwykły blok z kopalni, nie ściana sektora";
      }

      getConfig().addBarrierBlock(state.getBlock());
      return "§aŚciana sektora: " + name;
   }

   static void say(MinecraftClient client, String text) {
      if (client.player != null) {
         client.player.sendMessage(Text.literal("§b[AutoMiner] " + text), false);
      }
   }

   private interface Action {
      String run(MinecraftClient client, CommandContext<FabricClientCommandSource> ctx);
   }

   /** Komendy działają w wątku gry, a wynik trafia na czat. */
   private static com.mojang.brigadier.Command<FabricClientCommandSource> does(Action action) {
      return ctx -> {
         MinecraftClient client = MinecraftClient.getInstance();
         client.execute(() -> {
            String out = action.run(client, ctx);
            if (out != null) {
               say(client, out);
            }
         });
         return 1;
      };
   }

   private static LiteralArgumentBuilder<FabricClientCommandSource> sub(String name, Action action) {
      return literal(name).executes(does(action));
   }

   private static LiteralArgumentBuilder<FabricClientCommandSource> command(String root) {
      return literal(root)
         .executes(does((c, x) -> {
            openGuiPending = true;
            return null;
         }))
         .then(sub("toggle", (c, x) -> {
            AutoMinerEngine.toggle(c);
            return null;
         }))
         .then(sub("stash", (c, x) -> {
            AutoMinerEngine.triggerStashNow(c);
            return null;
         }))
         .then(sub("test", (c, x) -> {
            AutoMinerEngine.triggerTestStash(c);
            return null;
         }))
         .then(sub("testhome", (c, x) -> {
            AutoMinerEngine.triggerTestSaveHome(c);
            return null;
         }))
         .then(sub("testreturn", (c, x) -> {
            AutoMinerEngine.triggerTestReturnHome(c);
            return null;
         }))
         .then(sub("setchest", (c, x) -> markChest(c)))
         .then(sub("setbarrier", (c, x) -> markBarrier(c)))
         .then(sub("clearbarrier", (c, x) -> {
            getConfig().clearBarrierBlocks();
            return "§eZapomniano wskazane bloki. Ścianę sektora rozpoznaję sam";
         }))
         .then(sub("clearchest", (c, x) -> {
            getConfig().clearCustomStashChest();
            return "§eZapomniano skrzynkę. Szukam jej sam przy domu";
         }))
         .then(sub("list", (c, x) -> "§7Własne bloki: §f" + (getConfig().customBlocks.isEmpty() ? "brak" : String.join(", ", getConfig().customBlocks))))
         .then(sub("stats", (c, x) -> {
            AutoMinerEngine.buildChatStatsSummary(getConfig()).forEach(l -> c.player.sendMessage(Text.literal(l), false));
            return null;
         }).then(sub("reset", (c, x) -> {
            AutoMinerEngine.resetSessionStats(c);
            Stats.reset();
            return "§aWyzerowano statystyki";
         })))
         .then(literal("add").then(argument("blok", StringArgumentType.greedyString()).executes(does((c, x) -> {
            String id = StringArgumentType.getString(x, "blok");
            return getConfig().addCustomBlock(id) ? "§aDodano blok: §f" + id : "§cNie ma bloku: §f" + id;
         }))))
         .then(literal("remove").then(argument("blok", StringArgumentType.greedyString()).executes(does((c, x) -> {
            String id = StringArgumentType.getString(x, "blok");
            return getConfig().removeCustomBlock(id) ? "§eUsunięto blok: §f" + id : "§7Nie było go na liście: §f" + id;
         }))))
         .then(literal("basecmd").then(argument("komenda", StringArgumentType.greedyString()).executes(does((c, x) -> {
            getConfig().baseTpCommand = StringArgumentType.getString(x, "komenda");
            getConfig().baseHome = 0;
            getConfig().save();
            return "§aDo skrzynki prowadzi komenda §f/" + getConfig().baseTpCommand;
         }))))
         .then(literal("y").then(argument("wartosc", StringArgumentType.word()).executes(does((c, x) -> setHeight(c, StringArgumentType.getString(x, "wartosc"))))));
   }

   private static String setHeight(MinecraftClient client, String arg) {
      AutoMinerConfig cfg = getConfig();
      switch (arg.toLowerCase(Locale.ROOT)) {
         case "auto" -> cfg.yMode = AutoMinerConfig.YMode.AUTO_ORE;
         case "start" -> cfg.yMode = AutoMinerConfig.YMode.START_Y;
         default -> {
            try {
               cfg.customTargetY = Integer.parseInt(arg);
               cfg.yMode = AutoMinerConfig.YMode.CUSTOM;
            } catch (NumberFormatException e) {
               return "§cUżycie: /am y <liczba | auto | start>";
            }
         }
      }

      cfg.save();
      AutoMinerEngine.refreshTargetY(client);
      return "§aWysokość: §f" + (cfg.yMode == AutoMinerConfig.YMode.CUSTOM ? "Y " + cfg.customTargetY : cfg.yMode.label);
   }

   public static AutoMinerConfig getConfig() {
      if (config == null) {
         config = AutoMinerConfig.load();
      }

      return config;
   }

   static String toggleKeyName() {
      return toggleKey.getBoundKeyLocalizedText().getString();
   }

   static boolean isGuiKey(net.minecraft.client.input.KeyInput input) {
      return openGuiKey.matchesKey(input);
   }
}
