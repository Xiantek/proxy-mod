package com.autominer;

import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.function.Consumer;
import java.util.function.DoubleConsumer;
import java.util.function.IntConsumer;
import net.minecraft.block.Block;
import net.minecraft.block.Blocks;
import net.minecraft.client.MinecraftClient;
import net.minecraft.client.gui.Click;
import net.minecraft.client.gui.DrawContext;
import net.minecraft.client.gui.cursor.StandardCursors;
import net.minecraft.client.gui.screen.Screen;
import net.minecraft.client.gui.widget.TextFieldWidget;
import net.minecraft.client.input.KeyInput;
import net.minecraft.client.sound.PositionedSoundInstance;
import net.minecraft.item.Item;
import net.minecraft.item.ItemStack;
import net.minecraft.item.Items;
import net.minecraft.registry.Registries;
import net.minecraft.sound.SoundEvent;
import net.minecraft.sound.SoundEvents;
import net.minecraft.text.Text;
import net.minecraft.util.Identifier;
import net.minecraft.world.World;
import org.lwjgl.glfw.GLFW;

/**
 * Okno moda: z lewej przekrój kopalni, z prawej ustawienia. Rysuje się od nowa w każdej klatce,
 * a przy okazji zapisuje, co gdzie leży, żeby kliknięcie trafiło w to samo miejsce, które widać.
 */
public class AutoMinerScreen extends Screen {
   private enum Tab {
      MINE("Kopalnia", Items.IRON_PICKAXE), BASE("Baza", Items.CHEST), WORK("Praca", Items.REDSTONE), GUARD("Ochrona", Items.IRON_CHESTPLATE), RESULTS("Wyniki", Items.FILLED_MAP);

      final String label;
      final ItemStack icon;

      Tab(String label, Item icon) {
         this.label = label;
         this.icon = new ItemStack(icon);
      }
   }

   private record Hit(int x, int y, int w, int h, Runnable press, DoubleConsumer drag, IntConsumer wheel, boolean content) {
      boolean has(double mx, double my) {
         return mx >= x && my >= y && mx < x + w && my < y + h;
      }
   }

   /** Co stoi po prawej stronie wiersza. Dostaje prawą krawędź i górę wiersza. */
   private interface Control {
      void draw(DrawContext ctx, int right, int y);
   }

   private static final int TAB_H = 22;
   private static final int FOOT_H = 30;
   private static final int ROW_H = 25;
   /** Po ponownym otwarciu okno wraca tam, gdzie było. */
   private static Tab tab = Tab.MINE;

   private final Shaft shaft = new Shaft();
   private final List<Hit> hits = new ArrayList<>();
   private final Map<String, Float> fades = new HashMap<>();
   private final Map<String, TextFieldWidget> fields = new HashMap<>();
   private List<Block> found = List.of();
   private boolean showFound;
   private long pagedAt;
   private AutoMinerConfig cfg;
   private int left, top, panelW, panelH, bodyX;
   private int cx, cy, cw, viewTop, viewBottom;
   private int mouseX, mouseY;
   private float scroll, scrollTo;
   private int maxScroll;
   private DoubleConsumer dragX;
   private boolean dragLevel;
   /** Rysuje się część przewijana, a nie rama okna. */
   private boolean inside;
   private String message = "";
   private boolean good;
   private long messageUntil;
   private long lastNanos;
   private float frame;
   private Text tip;

   public AutoMinerScreen() {
      super(Text.literal("AutoMiner"));
   }

   @Override
   protected void init() {
      this.cfg = AutoMinerClient.getConfig();
      if (this.client != null && this.client.player != null) {
         Pickaxe.update(this.client.player, -100L);
      }

      this.panelW = Math.min(500, this.width - 12);
      this.panelH = Math.min(292, this.height - 10);
      this.left = (this.width - this.panelW) / 2;
      this.top = (this.height - this.panelH) / 2;
      Map<String, String> old = new HashMap<>();
      this.fields.forEach((k, f) -> old.put(k, f.getText()));
      this.fields.clear();
      this.field("block", "Szukaj bloku, np. glina", old.getOrDefault("block", ""), 64, this::search);
      this.field("command", "np. p dom", this.cfg.baseTpCommand, 100, t -> this.cfg.baseTpCommand = t);
      this.field("shaftX", "x", String.valueOf(this.cfg.shaftX), 9, t -> this.cfg.shaftX = number(t, this.cfg.shaftX));
      this.field("shaftZ", "z", String.valueOf(this.cfg.shaftZ), 9, t -> this.cfg.shaftZ = number(t, this.cfg.shaftZ));
   }

   private void field(String id, String hint, String value, int max, Consumer<String> changed) {
      TextFieldWidget f = new TextFieldWidget(this.textRenderer, 0, 0, 100, 12, Text.literal(hint));
      f.setDrawsBackground(false);
      f.setMaxLength(max);
      f.setEditableColor(Ui.BONE);
      f.setPlaceholder(Ui.styled(hint, Ui.Font.TEXT).withColor(0x85837B));
      f.setChangedListener(changed);
      f.setText(value);
      f.setVisible(false);
      this.fields.put(id, this.addSelectableChild(f));
   }

   private static int number(String text, int old) {
      try {
         return Integer.parseInt(text.trim());
      } catch (NumberFormatException e) {
         return old;
      }
   }

   private void change(Runnable what) {
      what.run();
      this.cfg.save();
      AutoMinerEngine.refreshTargetY(this.client);
   }

   private void toast(String text) {
      this.good = !text.startsWith("§c");
      this.message = text.replaceAll("§.", "");
      this.messageUntil = System.currentTimeMillis() + 5000L;
   }

   @Override
   public void removed() {
      this.cfg.save();
   }

   @Override
   public boolean shouldPause() {
      return false;
   }

   @Override
   public void renderBackground(DrawContext ctx, int mx, int my, float delta) {
      ctx.fill(0, 0, this.width, this.height, 0x90000000);
   }

   // ---- rama okna ----

   @Override
   public void render(DrawContext ctx, int mx, int my, float delta) {
      long now = System.nanoTime();
      this.frame = this.lastNanos == 0L ? 0.0F : Math.min(0.1F, (now - this.lastNanos) / 1.0E9F);
      this.lastNanos = now;
      this.mouseX = mx;
      this.mouseY = my;
      this.tip = null;
      this.hits.clear();
      this.inside = false;
      this.fields.values().forEach(f -> f.setVisible(false));
      int shaftW = this.panelW >= 400 ? 6 * Shaft.CELL : 5 * Shaft.CELL;
      this.bodyX = this.left + shaftW + 2;
      int right = this.left + this.panelW;
      int bodyY = this.top + TAB_H;
      int bottom = this.top + this.panelH;

      // Zakładki stoją za płytą okna, a wybrana łączy się z nią.
      this.tabs(ctx, right - 20);
      ctx.fill(this.left, this.top, this.bodyX, bottom, Ui.EDGE);
      ctx.fill(this.bodyX - 1, bodyY, right, bottom, Ui.EDGE);
      ctx.fill(this.bodyX, bodyY + 1, right - 1, bottom - 1, Ui.ROCK);
      ctx.fill(this.bodyX, bodyY + 1, right - 1, bodyY + 2, Ui.LIGHT);
      this.activeTab(ctx, right - 20);
      this.shaft(ctx, shaftW);
      this.closeButton(ctx, right);
      this.footer(ctx, right, bottom);

      this.cx = this.bodyX + 9;
      this.cw = right - 11 - this.cx;
      this.viewTop = bodyY + 3;
      this.viewBottom = bottom - FOOT_H - 1;
      this.scrollTo = Math.clamp(this.scrollTo, 0, this.maxScroll);
      this.scroll += (this.scrollTo - this.scroll) * (1.0F - (float)Math.exp(-this.frame * 18.0F));
      this.cy = this.viewTop + 7 - Math.round(this.scroll);
      int start = this.cy;
      this.inside = true;
      ctx.enableScissor(this.bodyX, this.viewTop, right - 1, this.viewBottom);
      switch (tab) {
         case MINE -> this.mine(ctx);
         case BASE -> this.base(ctx);
         case WORK -> this.work(ctx);
         case GUARD -> this.guard(ctx);
         case RESULTS -> this.results(ctx);
      }

      ctx.disableScissor();
      this.inside = false;
      int full = this.cy - start + 8;
      int view = this.viewBottom - this.viewTop;
      this.maxScroll = Math.max(0, full - view);
      if (this.maxScroll > 0) {
         int bar = Math.max(16, view * view / full);
         int at = this.viewTop + Math.round((view - bar) * this.scroll / this.maxScroll);
         ctx.fill(right - 5, this.viewTop, right - 2, this.viewBottom, Ui.WELL);
         ctx.fill(right - 5, at, right - 2, at + bar, Ui.LIGHT);
      }

      this.message(ctx, right);
      if (this.under(mx, my) != null) {
         ctx.setCursor(StandardCursors.POINTING_HAND);
      }

      if (this.tip != null) {
         ctx.drawTooltip(this.textRenderer, this.tip, mx, my);
      }
   }

   private int tabWidth(Tab t, int room) {
      int wide = 0;
      for (Tab each : Tab.values()) {
         wide += 30 + Ui.width(each.label, Ui.Font.BOLD);
      }

      boolean all = wide <= room;
      return all || t == tab ? 30 + Ui.width(t.label, Ui.Font.BOLD) : 24;
   }

   private void tabs(DrawContext ctx, int right) {
      int x = this.bodyX + 4;
      int room = right - x;
      for (Tab t : Tab.values()) {
         int w = this.tabWidth(t, room);
         if (t != tab) {
            boolean over = this.over(x, this.top + 3, w - 2, TAB_H - 3);
            int y = this.top + 4;
            ctx.fill(x, y, x + w - 2, this.top + TAB_H + 1, Ui.EDGE);
            ctx.fill(x + 1, y + 1, x + w - 3, this.top + TAB_H, over ? Ui.LEDGE : Ui.WELL);
            this.tabFace(ctx, t, x, y - 1, w, over ? Ui.BONE : Ui.ASH);
            this.hit(x, y, w - 2, TAB_H - 4, () -> this.open(t));
         }

         x += w;
      }
   }

   private void activeTab(DrawContext ctx, int right) {
      int x = this.bodyX + 4;
      int room = right - x;
      for (Tab t : Tab.values()) {
         int w = this.tabWidth(t, room);
         if (t == tab) {
            ctx.fill(x, this.top, x + w - 2, this.top + TAB_H + 1, Ui.EDGE);
            ctx.fill(x + 1, this.top + 1, x + w - 3, this.top + TAB_H + 2, Ui.ROCK);
            ctx.fill(x + 1, this.top + 1, x + w - 3, this.top + 3, Ui.TORCH);
            this.tabFace(ctx, t, x, this.top - 1, w, Ui.BONE);
         }

         x += w;
      }
   }

   private void tabFace(DrawContext ctx, Tab t, int x, int y, int w, int color) {
      ctx.drawItem(t.icon, x + 4, y + 4);
      if (w > 24) {
         Ui.text(ctx, t.label, Ui.Font.BOLD, x + 22, y + 8, color);
      } else if (this.over(x, y, w - 2, TAB_H)) {
         this.tip = Text.literal(t.label);
      }
   }

   private void open(Tab t) {
      tab = t;
      this.scroll = this.scrollTo = 0.0F;
      this.setFocused(null);
   }

   private void closeButton(DrawContext ctx, int right) {
      int x = right - 17;
      int y = this.top + 3;
      boolean over = this.over(x, y, 16, 16);
      int color = over ? Ui.LAVA : Ui.ASH;
      for (int i = 0; i < 7; i++) {
         ctx.fill(x + 4 + i, y + 5 + i, x + 6 + i, y + 6 + i, color);
         ctx.fill(x + 10 - i, y + 5 + i, x + 12 - i, y + 6 + i, color);
      }

      this.hit(x, y, 16, 16, this::close);
   }

   private Integer target() {
      return switch (this.cfg.yMode) {
         case AUTO_ORE -> this.cfg.getSuggestedYForSelectedOres(this.nether());
         case CUSTOM -> Integer.valueOf(this.nether() ? Math.clamp(this.cfg.customTargetY, 5, 120) : this.cfg.customTargetY);
         case START_Y -> this.client.player == null ? null : this.client.player.getBlockPos().getY();
      };
   }

   private void shaft(DrawContext ctx, int w) {
      this.shaft.place(this.left + 1, this.top + 1, w, this.panelH - 2, this.nether());
      this.shaft.render(ctx, this.cfg, this.target(), this.mouseX, this.mouseY, true, this.frame);
      OreType ore = this.shaft.oreAt(this.mouseX, this.mouseY);
      if (ore != null) {
         this.tip = Text.literal(ore.displayName() + ", najlepiej na Y " + ore.suggestedY(this.nether()));
      }

      this.hits.add(new Hit(this.shaft.x, this.shaft.y, w, this.shaft.h, () -> {
         OreType picked = this.shaft.oreAt(this.mouseX, this.mouseY);
         if (picked != null) {
            this.change(() -> this.cfg.toggleOre(picked));
         } else {
            this.dragLevel = true;
            this.pickLevel(this.mouseY);
         }
      }, null, d -> this.setLevel((this.target() == null ? 0 : this.target()) + d), false));
   }

   private void pickLevel(double my) {
      this.setLevel(this.shaft.level(my));
   }

   private void setLevel(int level) {
      this.change(() -> {
         this.cfg.yMode = AutoMinerConfig.YMode.CUSTOM;
         this.cfg.customTargetY = level;
      });
   }

   private void footer(DrawContext ctx, int right, int bottom) {
      int y = bottom - FOOT_H - 1;
      ctx.fill(this.bodyX, y, right - 1, bottom - 1, Ui.WELL);
      ctx.fill(this.bodyX, y, right - 1, y + 1, Ui.EDGE);
      boolean running = AutoMinerEngine.isRunning();
      AutoMinerEngine.State state = AutoMinerEngine.getState();
      boolean busy = running || state == AutoMinerEngine.State.STASHING;
      String text = running ? "Zatrzymaj" : "Zacznij kopać";
      int w = Ui.width(text, Ui.Font.BOLD) + 26;
      this.button(ctx, right - 8, y + 5, w, 20, text, running ? Look.DANGER : Look.MAIN, () -> {
         MinecraftClient c = this.client;
         if (!AutoMinerEngine.isRunning()) {
            // Najpierw zamyka okno, bo kopanie czeka, dopóki jest otwarte.
            this.close();
         }

         AutoMinerEngine.toggle(c);
      });
      this.lamp(ctx, this.bodyX + 9, y + 7, busy ? 1.0F : 0.0F);
      int room = right - 8 - w - this.bodyX - 42;
      String title = busy ? sentence(state.label) : this.nothingPicked() ? "Nie wybrano żadnej rudy" : "Gotowy do kopania";
      String under = busy ? AutoMinerEngine.getDetail() : this.nothingPicked() ? "Zaznacz ją w zakładce Kopalnia" : "Klawisz " + AutoMinerClient.toggleKeyName() + " włącza i wyłącza";
      Ui.text(ctx, Ui.fit(title, Ui.Font.BOLD, room), Ui.Font.BOLD, this.bodyX + 32, y + 6, Ui.BONE);
      Ui.text(ctx, Ui.fit(under.isEmpty() ? "Pracuję" : under, Ui.Font.SMALL, room), Ui.Font.SMALL, this.bodyX + 32, y + 17, Ui.ASH);
   }

   static String sentence(String label) {
      return label.isEmpty() ? label : label.charAt(0) + label.substring(1).toLowerCase(Locale.ROOT);
   }

   private boolean nothingPicked() {
      return this.cfg.selectedOres.isEmpty() && this.cfg.customBlocks.isEmpty();
   }

   private void message(DrawContext ctx, int right) {
      long left = this.messageUntil - System.currentTimeMillis();
      if (left <= 0L) {
         return;
      }

      String text = Ui.fit(this.message, Ui.Font.BOLD, this.cw - 24);
      int y = this.viewBottom - 22 + (int)Math.max(0L, 22L - left / 12L);
      ctx.enableScissor(this.bodyX, this.viewTop, right - 1, this.viewBottom);
      ctx.fill(this.bodyX, y, right - 1, y + 22, this.good ? Ui.TORCH : Ui.LAVA_FILL);
      Ui.text(ctx, text, Ui.Font.BOLD, this.bodyX + 10, y + 7, this.good ? Ui.INK : Ui.BONE);
      ctx.disableScissor();
   }

   // ---- Kopalnia ----

   private void mine(DrawContext ctx) {
      this.heading(ctx, "Co kopać");
      int right = this.cx + this.cw;
      right -= this.link(ctx, right, this.cy - 13, "Wyczyść", () -> this.change(this.cfg::clearAllOres)) + 10;
      this.link(ctx, right, this.cy - 13, "Zaznacz wszystko", () -> this.change(this.cfg::selectAllOres));
      OreType[] all = OreType.values();
      int columns = this.cw >= 290 ? 4 : this.cw >= 230 ? 3 : 2;
      int w = (this.cw - 3 * (columns - 1)) / columns;
      int h = 22;
      for (int i = 0; i < all.length; i++) {
         OreType ore = all[i];
         int x = this.cx + i % columns * (w + 3);
         int y = this.cy + i / columns * (h + 3);
         this.pick(ctx, x, y, w, h, ore.iconStack(), ore.displayName(), this.cfg.isOreSelected(ore), () -> this.change(() -> this.cfg.toggleOre(ore)));
      }

      this.cy += (all.length + columns - 1) / columns * (h + 3) + 7;
      this.heading(ctx, "Wysokość tunelu");
      AutoMinerConfig.YMode[] modes = AutoMinerConfig.YMode.values();
      String[] names = new String[modes.length];
      for (AutoMinerConfig.YMode m : modes) {
         names[m.ordinal()] = m.label;
      }

      boolean custom = this.cfg.yMode == AutoMinerConfig.YMode.CUSTOM;
      Integer now = this.target();
      boolean narrow = this.cw < 260;
      this.segments(ctx, this.cx, narrow ? this.cw : this.cw - 78, names, this.cfg.yMode.ordinal(), i -> this.change(() -> this.cfg.yMode = modes[i]));
      this.cy += narrow ? 22 : 0;
      this.steps(ctx, this.cx + this.cw, this.cy - 3, now == null ? 0 : now, now == null ? "Y ?" : "Y " + now, -59, 250, this::setLevel, custom);
      this.cy += 24;
      this.hint(ctx, switch (this.cfg.yMode) {
         case AUTO_ORE -> now == null ? "Zaznacz rudę, a mod sam dobierze wysokość." : "Bot sam zejdzie schodkami na Y " + now + ".";
         case CUSTOM -> "Możesz też przeciągnąć tunel na przekroju z lewej.";
         case START_Y -> "Tunel pójdzie tam, gdzie staniesz przy starcie.";
      });
      int level = Pickaxe.level();
      this.row(ctx, "Dopasuj kopanie do kilofa", level > 0 ? "Efficiency " + level + ": " + Pickaxe.describe() : "Kilof trzymaj na pasku", this.cfg.autoRange, v -> this.cfg.autoRange = v, (c, edge, y) -> Ui.right(c, "zasięg " + Pickaxe.range(this.cfg) + " bl.", Ui.Font.PIXEL, edge, y + 8, Ui.BONE));
      if (!this.cfg.autoRange) {
         this.row(ctx, "Zasięg szukania rud", "Z tylu bloków bot skręca do rudy", true, null, this.slider(this.cfg.oreScanRadius, 1, 12, " bl.", v -> this.cfg.oreScanRadius = v));
      }

      this.cy += 7;
      this.heading(ctx, "Inne bloki");
      if (this.showFound) {
         // Wyniki wyszukiwania muszą być widoczne, a nie schowane pod dolną belką.
         this.showFound = false;
         this.scrollTo = this.cy + Math.round(this.scroll) - this.viewTop - 22;
      }

      this.input(ctx, "block", this.cx, this.cy, this.cw);
      this.cy += 23;
      int half = (this.cw - 3) / 2;
      for (int i = 0; i < this.found.size(); i++) {
         Block b = this.found.get(i);
         this.pick(ctx, this.cx + i % 2 * (half + 3), this.cy + i / 2 * 25, half, 22, new ItemStack(b), b.getName().getString(), false, () -> {
            this.change(() -> this.cfg.addCustomBlock(Registries.BLOCK.getId(b).toString()));
            this.fields.get("block").setText("");
         });
      }

      this.cy += (this.found.size() + 1) / 2 * 25;
      String typed = this.fields.get("block").getText().trim();
      if (this.found.isEmpty() && typed.length() >= 2) {
         this.hint(ctx, "Nie ma takiego bloku. Spróbuj krótszej nazwy.");
      }

      List<String> mine = List.copyOf(this.cfg.customBlocks);
      for (int i = 0; i < mine.size(); i++) {
         String id = mine.get(i);
         Identifier key = Identifier.tryParse(id);
         Block b = key == null ? null : Registries.BLOCK.get(key);
         int x = this.cx + i % 2 * (half + 3);
         int y = this.cy + i / 2 * 25;
         this.pick(ctx, x, y, half, 22, b == null ? ItemStack.EMPTY : new ItemStack(b), b == null ? id : b.getName().getString(), true, () -> this.change(() -> this.cfg.removeCustomBlock(id)));
         if (this.over(x, y, half, 22)) {
            this.tip = Text.literal("Kliknij, żeby usunąć");
         }
      }

      this.cy += (mine.size() + 1) / 2 * 25;
   }

   /** Bloki, których nazwa po polsku albo po angielsku zawiera wpisany tekst. */
   private void search(String typed) {
      String q = typed.trim().toLowerCase(Locale.ROOT);
      if (q.length() < 2) {
         this.found = List.of();
         return;
      }

      String id = q.replace(' ', '_');
      this.found = Registries.BLOCK
         .stream()
         .filter(b -> b.asItem() != Items.AIR && !this.cfg.isTargetOreBlock(b))
         .filter(b -> b.getName().getString().toLowerCase(Locale.ROOT).contains(q) || Registries.BLOCK.getId(b).getPath().contains(id))
         .sorted(Comparator.comparingInt((Block b) -> b.getName().getString().toLowerCase(Locale.ROOT).startsWith(q) ? 0 : 1).thenComparingInt(b -> b.getName().getString().length()))
         .limit(6L)
         .toList();
      this.showFound = !this.found.isEmpty();
   }

   // ---- Baza ----

   private void base(DrawContext ctx) {
      this.route(ctx);
      this.row(ctx, "Zanoś rudy do skrzynki", "Gdy ekwipunek jest pełny i ma tyle stosów rud", this.cfg.autoStashGold, v -> this.cfg.autoStashGold = v, this.counter(this.cfg.stashGoldThresholdStacks, " st.", 1, 27, v -> this.cfg.stashGoldThresholdStacks = v));
      this.row(ctx, "Wróć do kopalni po śmierci", "Do miejsca sprzed ostatniego kursu", this.cfg.returnAfterDeath, v -> this.cfg.returnAfterDeath = v, null);
      this.cy += 7;
      this.heading(ctx, "Skrzynka");
      boolean set = this.cfg.hasCustomStashChest;
      ctx.drawItem(new ItemStack(Items.CHEST), this.cx + 2, this.cy + 2);
      Ui.text(ctx, set ? this.cfg.stashChestX + " " + this.cfg.stashChestY + " " + this.cfg.stashChestZ : "Nie zaznaczona", set ? Ui.Font.PIXEL : Ui.Font.BOLD, this.cx + 24, this.cy + 1, Ui.BONE);
      Ui.text(ctx, set ? "Tu trafiają rudy" : "Bot sam poszuka jej przy domu", Ui.Font.SMALL, this.cx + 24, this.cy + 12, Ui.ASH);
      if (Ui.width("Zaznacz tę, na którą patrzę", Ui.Font.BOLD) + Ui.width("Zapomnij", Ui.Font.BOLD) + 150 > this.cw) {
         this.cy += 25;
      }

      int w = this.button(ctx, this.cx + this.cw, this.cy, 0, 20, "Zaznacz tę, na którą patrzę", Look.PLAIN, () -> this.toast(AutoMinerClient.markChest(this.client)));
      if (set) {
         this.button(ctx, this.cx + this.cw - w - 4, this.cy, 0, 20, "Zapomnij", Look.PLAIN, () -> this.change(this.cfg::clearCustomStashChest));
      }

      this.cy += 26;
      this.row(ctx, "Do skrzynki prowadzi szyb", "Bez współrzędnych bot szuka go sam", this.cfg.hasShaft, v -> this.cfg.hasShaft = v, null);
      if (this.cfg.hasShaft) {
         int b = Ui.width("Moja pozycja", Ui.Font.BOLD) + 16;
         int each = (this.cw - b - 32) / 2;
         this.input(ctx, "shaftX", this.cx + 24, this.cy, each);
         this.input(ctx, "shaftZ", this.cx + 28 + each, this.cy, each);
         this.button(ctx, this.cx + this.cw, this.cy, b, 19, "Moja pozycja", Look.PLAIN, () -> {
            if (this.client.player != null) {
               this.fields.get("shaftX").setText(String.valueOf(this.client.player.getBlockPos().getX()));
               this.fields.get("shaftZ").setText(String.valueOf(this.client.player.getBlockPos().getZ()));
            }
         });
         this.cy += 24;
      }

      this.cy += 7;
      this.heading(ctx, "Wypróbuj teraz");
      int x = this.cx;
      String[] names = {"Odłóż i wróć", "Zapisz kopalnię", "Wróć do kopalni"};
      Runnable[] actions = {() -> AutoMinerEngine.triggerTestStash(this.client), () -> AutoMinerEngine.triggerTestSaveHome(this.client), () -> AutoMinerEngine.triggerTestReturnHome(this.client)};
      for (int i = 0; i < names.length; i++) {
         Runnable action = actions[i];
         int width = Ui.width(names[i], Ui.Font.BOLD) + 16;
         if (x > this.cx && x + width > this.cx + this.cw) {
            x = this.cx;
            this.cy += 25;
         }

         this.button(ctx, x + width, this.cy, width, 20, names[i], Look.PLAIN, () -> {
            this.close();
            action.run();
         });
         x += width + 4;
      }

      this.cy += 22;
   }

   /** Trasa kursu: kopalnia, tory, skrzynka. Wagonik stoi tam, gdzie akurat jest bot. */
   private void route(DrawContext ctx) {
      int h = 58;
      int side = Math.min(112, (this.cw - 48) / 2);
      int y = this.cy;
      Ui.well(ctx, this.cx, y, this.cw, h);
      int railY = y + 12;
      int from = this.cx + 28;
      int to = this.cx + this.cw - 28;
      ctx.enableScissor(from, y + 1, to, y + h - 1);
      for (int x = from; x < to; x += 16) {
         ctx.getMatrices().pushMatrix();
         ctx.getMatrices().translate(x + 16, railY);
         ctx.getMatrices().rotate((float)Math.PI / 2.0F);
         Ui.block(ctx, "rail", 0, 0, 0xFFB5B5B5);
         ctx.getMatrices().popMatrix();
      }

      ctx.disableScissor();
      ctx.drawItem(new ItemStack(Items.IRON_PICKAXE), this.cx + 8, railY);
      ctx.drawItem(new ItemStack(Items.CHEST), this.cx + this.cw - 24, railY);
      float at = this.fade("cart", AutoMinerEngine.tripPosition(), 2.0F);
      ctx.drawItem(new ItemStack(at > 0.6F ? Items.CHEST_MINECART : Items.MINECART), from + 4 + Math.round((to - from - 24) * at), railY - 3);
      this.stop(ctx, this.cx + 8, y + 33, side, "Kopalnia", this.cfg.mineHome, v -> {
         if (v != this.cfg.baseHome) {
            this.cfg.mineHome = v;
         } else {
            this.toast("§cTen numer ma już dom przy skrzynce");
         }
      });
      int bx = this.cx + this.cw - 8 - side;
      if (this.cfg.baseHome > 0) {
         this.stop(ctx, bx, y + 33, side, "Skrzynka", this.cfg.baseHome, v -> {
            if (v != this.cfg.mineHome) {
               this.cfg.baseHome = v;
            } else {
               this.toast("§cTen numer ma już kopalnia");
            }
         });
      } else {
         this.input(ctx, "command", bx, y + 33, side);
      }

      this.cy += h + 5;
      boolean home = this.cfg.baseHome > 0;
      this.hint(ctx, home ? "Dom " + this.cfg.mineHome + " zapisuje się sam przed kursem. Dom " + this.cfg.baseHome + " zapisz przy skrzynce." : "Do skrzynki prowadzi komenda. Wpisz ją bez ukośnika.");
      this.cy -= 3;
      this.link(ctx, this.cx + Ui.width(home ? "Zamiast domu użyj komendy" : "Zamiast komendy użyj domu", Ui.Font.SMALL), this.cy, home ? "Zamiast domu użyj komendy" : "Zamiast komendy użyj domu", () -> this.change(() -> this.cfg.baseHome = home ? 0 : this.cfg.mineHome == 3 ? 2 : 3));
      this.cy += 17;
   }

   private void stop(DrawContext ctx, int x, int y, int w, String name, int number, IntConsumer set) {
      int room = w - 72;
      if (room >= 20) {
         Ui.text(ctx, Ui.fit(name, Ui.Font.BOLD, room), Ui.Font.BOLD, x, y + 5, Ui.BONE);
      }

      this.steps(ctx, x + w, y - 3, number, "dom " + number, 1, 27, set, true);
   }

   // ---- Praca, Ochrona ----

   private void work(DrawContext ctx) {
      boolean best = this.cfg.isBest();
      this.row(ctx, "Najlepsze ustawienia pod urobek", "Rud, domów i zasad wychodzenia nie zmienia", true, null, (c, edge, y) -> {
         if (best) {
            Ui.right(c, "ustawione", Ui.Font.PIXEL, edge, y + 8, Ui.TORCH);
         } else {
            this.button(c, edge, y + 3, 0, 18, "Ustaw", Look.MAIN, () -> {
               this.change(this.cfg::applyBest);
               this.toast("Włączono najlepsze ustawienia");
            });
         }
      });
      this.cy += 5;
      this.row(ctx, "Jedz automatycznie", "Od tylu udek. Jedzenie trzymaj na pasku", this.cfg.autoEat, v -> this.cfg.autoEat = v, this.pips("hud/food_full", "hud/food_half", "hud/food_empty", this.cfg.eatHungerThreshold, 2, 19, v -> this.cfg.eatHungerThreshold = v));
      this.row(ctx, "Naprawiaj kilof komendą /repair", "Gdy zostanie mu tyle wytrzymałości", this.cfg.autoRepair, v -> this.cfg.autoRepair = v, this.slider(this.cfg.repairDurabilityThreshold, 5, 300, "", v -> this.cfg.repairDurabilityThreshold = v));
      this.row(ctx, "Sprzedawaj śmieci", "Najpierw /sell, a reszta do /kosz", this.cfg.autoSellJunk, v -> this.cfg.autoSellJunk = v, null);
      this.row(ctx, "Zbieraj wykopane rudy", "Podchodzi po to, co wypadło", this.cfg.collectOreDrops, v -> this.cfg.collectOreDrops = v, null);
      this.row(ctx, "Biegnij, gdy droga jest wolna", null, this.cfg.autoSprint, v -> this.cfg.autoSprint = v, null);
      this.row(ctx, "Kop także w menu Esc", "Gra może działać w tle", this.cfg.mineInEsc, v -> this.cfg.mineInEsc = v, null);
      this.row(ctx, "Pokazuj mały panel w grze", "Stan, wysokość i tempo w rogu ekranu", this.cfg.showHud, v -> this.cfg.showHud = v, null);
   }

   private void guard(DrawContext ctx) {
      this.row(ctx, "Omijaj lawę, wodę i przepaście", "Także sypki piasek i żwir", this.cfg.avoidAllHazards, v -> this.cfg.avoidAllHazards = v, null);
      this.row(ctx, "Broń się przed mobami", "Walczy, ucieka przed wybuchem, zastawia tunel", this.cfg.mobGuard, v -> this.cfg.mobGuard = v, null);
      this.cy += 7;
      this.wall(ctx);
      this.cy += 7;
      this.heading(ctx, "Wyjdź z serwera, gdy");
      this.row(ctx, "zbliży się gracz", "Bliżej niż tyle bloków", this.cfg.disconnectOnPlayer, v -> this.cfg.disconnectOnPlayer = v, this.slider(this.cfg.playerDisconnectRadius, 10, 128, " m", v -> this.cfg.playerDisconnectRadius = v));
      this.row(ctx, "zostanie mało życia", "Tyle serc albo mniej", this.cfg.disconnectOnLowHealth, v -> this.cfg.disconnectOnLowHealth = v, this.pips("hud/heart/full", "hud/heart/half", "hud/heart/container", Math.round(this.cfg.minHealthHearts * 2.0F), 2, 20, v -> this.cfg.minHealthHearts = v / 2.0F));
      this.row(ctx, "skończy się miejsce", "I nie da się nic sprzedać ani odłożyć", this.cfg.disconnectOnFullInv, v -> this.cfg.disconnectOnFullInv = v, null);
      this.cy += 7;
      this.heading(ctx, "Kiedy pilnować");
      this.row(ctx, "Tylko podczas kopania", "Poza kopaniem bot nie wychodzi z serwera", this.cfg.safetyOnlyWhileMining, v -> this.cfg.safetyOnlyWhileMining = v, null);
      this.row(ctx, "Pomijaj postacie spoza listy Tab", "Na przykład boty ze spawna", this.cfg.ignoreNonTabPlayers, v -> this.cfg.ignoreNonTabPlayers = v, null);
   }

   /** Ściana sektora: bot rozpoznaje ją sam, a nietypowy blok można mu wskazać. */
   private void wall(DrawContext ctx) {
      this.heading(ctx, "Ściana sektora");
      List<String> marked = List.copyOf(this.cfg.barrierBlocks);
      Identifier key = marked.isEmpty() ? null : Identifier.tryParse(marked.getFirst());
      Block first = key == null ? Blocks.BARRIER : Registries.BLOCK.get(key);
      ctx.drawItem(new ItemStack(first), this.cx + 2, this.cy + 2);
      String name = first.getName().getString() + (marked.size() > 1 ? " i jeszcze " + (marked.size() - 1) : "");
      Ui.text(ctx, marked.isEmpty() ? "Bot rozpoznaje ją sam" : name, Ui.Font.BOLD, this.cx + 24, this.cy + 1, Ui.BONE);
      Ui.text(ctx, marked.isEmpty() ? "Wskaż blok, jeśli jej nie widzi" : "Od tego bloku bot się oddala", Ui.Font.SMALL, this.cx + 24, this.cy + 12, Ui.ASH);
      if (Ui.width("Wskaż ten, na który patrzę", Ui.Font.BOLD) + Ui.width("Zapomnij", Ui.Font.BOLD) + 150 > this.cw) {
         this.cy += 25;
      }

      int w = this.button(ctx, this.cx + this.cw, this.cy, 0, 20, "Wskaż ten, na który patrzę", Look.PLAIN, () -> this.toast(AutoMinerClient.markBarrier(this.client)));
      if (!marked.isEmpty()) {
         this.button(ctx, this.cx + this.cw - w - 4, this.cy, 0, 20, "Zapomnij", Look.PLAIN, () -> this.change(this.cfg::clearBarrierBlocks));
      }

      this.cy += 25;
   }

   // ---- Wyniki ----

   private static String pieces(int n) {
      int ten = n % 10;
      int hundred = n % 100;
      return n == 1 ? "sztuka" : ten >= 2 && ten <= 4 && (hundred < 12 || hundred > 14) ? "sztuki" : "sztuk";
   }

   private void results(DrawContext ctx) {
      long ms = AutoMinerEngine.getSessionDurationMs();
      int items = AutoMinerEngine.getTotalOreItemsCollected(this.cfg);
      if (ms < 1000L && items == 0) {
         ctx.drawItem(new ItemStack(Items.FILLED_MAP), this.cx + this.cw / 2 - 8, this.cy + 44);
         Ui.center(ctx, "Jeszcze nic nie wykopano", Ui.Font.BOLD, this.cx + this.cw / 2, this.cy + 66, Ui.BONE);
         Ui.center(ctx, "Zacznij kopać, a zobaczysz tu wykres i rudy.", Ui.Font.SMALL, this.cx + this.cw / 2, this.cy + 79, Ui.ASH);
         this.cy += 100;
         return;
      }

      Ui.large(ctx, String.valueOf(items), this.cx, this.cy, Ui.TORCH);
      int x = this.cx + Ui.width(String.valueOf(items), Ui.Font.PIXEL) * 2 + 6;
      Ui.text(ctx, pieces(items) + " w " + AutoMinerEngine.formatDuration(ms), Ui.Font.BOLD, x, this.cy - 1, Ui.BONE);
      Ui.text(ctx, AutoMinerEngine.formatPerHour(items, ms).replace("/h", "").replace("—", "0") + " na godzinę", Ui.Font.SMALL, x, this.cy + 10, Ui.ASH);
      this.button(ctx, this.cx + this.cw, this.cy - 2, 0, 20, "Wyzeruj", Look.PLAIN, () -> {
         AutoMinerEngine.resetSessionStats(this.client);
         Stats.reset();
      });
      this.cy += 26;
      this.chart(ctx);
      List<OreType> list = new ArrayList<>();
      for (OreType o : OreType.values()) {
         if (AutoMinerEngine.getOreItemsCollected(o) > 0) {
            list.add(o);
         }
      }

      list.sort(Comparator.comparingInt((OreType o) -> -AutoMinerEngine.getOreItemsCollected(o)));
      int most = list.isEmpty() ? 1 : AutoMinerEngine.getOreItemsCollected(list.getFirst());
      for (OreType o : list) {
         int count = AutoMinerEngine.getOreItemsCollected(o);
         ctx.drawItem(o.iconStack(), this.cx, this.cy);
         Ui.text(ctx, o.displayName(), Ui.Font.BOLD, this.cx + 22, this.cy + 4, Ui.BONE);
         int bx = this.cx + 84;
         int room = this.cw - 84 - 92;
         ctx.fill(bx, this.cy + 5, bx + room, this.cy + 11, Ui.WELL);
         ctx.fill(bx, this.cy + 5, bx + Math.max(2, room * count / most), this.cy + 11, 0xFF000000 | o.accentColor());
         Ui.right(ctx, String.valueOf(count), Ui.Font.PIXEL, this.cx + this.cw - 50, this.cy + 4, Ui.BONE);
         Ui.right(ctx, AutoMinerEngine.formatPerHour(count, ms), Ui.Font.SMALL, this.cx + this.cw, this.cy + 4, Ui.ASH);
         this.cy += 20;
      }
   }

   /** Ile rud wpadło w każdej minucie kopania. */
   private void chart(DrawContext ctx) {
      int h = 84;
      Ui.well(ctx, this.cx, this.cy, this.cw, h);
      int[] values = Stats.values();
      int most = 0;
      for (int v : values) {
         most = Math.max(most, v);
      }

      int x0 = this.cx + 28;
      int y0 = this.cy + h - 15;
      int plotW = this.cw - 36;
      int plotH = h - 24;
      int step = Math.max(1, (most + 2) / 3);
      int limit = step * 3;
      for (int v = 0; v <= limit; v += step) {
         int y = y0 - plotH * v / limit;
         ctx.fill(x0, y, x0 + plotW, y + 1, v == 0 ? Ui.LIGHT : 0xFF2C2D35);
         Ui.right(ctx, String.valueOf(v), Ui.Font.SMALL, x0 - 5, y - 4, Ui.ASH);
      }

      int slots = Math.max(12, values.length);
      double slot = (double)plotW / slots;
      int hover = -1;
      for (int i = 0; i < values.length; i++) {
         int x = x0 + (int)(i * slot);
         int x2 = Math.max(x + 1, x0 + (int)((i + 1) * slot) - 1);
         boolean over = this.over(x, y0 - plotH, x2 - x + 1, plotH);
         int height = plotH * values[i] / limit;
         if (values[i] > 0) {
            ctx.fill(x, y0 - Math.max(1, height), x2, y0, over ? Ui.BONE : Ui.TORCH);
         }

         hover = over ? i : hover;
      }

      Ui.text(ctx, values.length < 2 ? "start" : values.length - 1 + " min temu", Ui.Font.SMALL, x0, y0 + 4, Ui.ASH);
      Ui.right(ctx, "rudy na minutę", Ui.Font.SMALL, x0 + plotW, y0 + 4, Ui.ASH);
      if (hover >= 0) {
         int ago = values.length - 1 - hover;
         this.tip = Text.literal((ago == 0 ? "Teraz: " : ago + " min temu: ") + values[hover] + " " + pieces(values[hover]));
      }

      this.cy += h + 9;
   }

   // ---- elementy ----

   private enum Look {
      MAIN(Ui.TORCH, 0xFFFFD583, Ui.TORCH_DARK, Ui.INK), PLAIN(Ui.LEDGE, Ui.LIGHT, 0xFF202128, Ui.BONE), DANGER(Ui.LAVA_FILL, 0xFFE0694E, Ui.LAVA_DARK, Ui.BONE);

      final int fill;
      final int light;
      final int dark;
      final int text;

      Look(int fill, int light, int dark, int text) {
         this.fill = fill;
         this.light = light;
         this.dark = dark;
         this.text = text;
      }
   }

   /** Przycisk dosunięty do prawej. Szerokość 0 oznacza: tyle, ile zajmie napis. Zwraca szerokość. */
   private int button(DrawContext ctx, int right, int y, int w, int h, String text, Look look, Runnable action) {
      int width = w > 0 ? w : Ui.width(text, Ui.Font.BOLD) + 16;
      int x = right - width;
      float f = this.fade("b" + text, this.over(x, y, width, h) ? 1.0F : 0.0F, 16.0F);
      ctx.fill(x - 1, y - 1, x + width + 1, y + h + 1, Ui.EDGE);
      Ui.slab(ctx, x, y, width, h, Ui.mix(look.fill, 0xFFFFFFFF, f * 0.12F), look.light, look.dark);
      Ui.center(ctx, text, Ui.Font.BOLD, x + width / 2, y + (h - 9) / 2, look.text);
      this.hit(x, y, width, h, action);
      return width;
   }

   private int link(DrawContext ctx, int right, int y, String text, Runnable action) {
      int w = Ui.width(text, Ui.Font.SMALL);
      boolean over = this.over(right - w - 2, y - 2, w + 4, 13);
      Ui.text(ctx, text, Ui.Font.SMALL, right - w, y, over ? Ui.TORCH : Ui.ASH);
      ctx.fill(right - w, y + 10, right, y + 11, over ? Ui.TORCH_DARK : Ui.LEDGE);
      this.hit(right - w - 2, y - 2, w + 4, 13, action);
      return w;
   }

   private void heading(DrawContext ctx, String text) {
      Ui.text(ctx, text, Ui.Font.PIXEL, this.cx, this.cy, Ui.BONE);
      this.cy += 14;
   }

   private void hint(DrawContext ctx, String text) {
      Ui.text(ctx, Ui.fit(text, Ui.Font.SMALL, this.cw), Ui.Font.SMALL, this.cx, this.cy, Ui.ASH);
      this.cy += 14;
   }

   /** Ruda albo blok do zaznaczenia. Zaznaczone świecą, reszta jest przygaszona. */
   private void pick(DrawContext ctx, int x, int y, int w, int h, ItemStack icon, String name, boolean on, Runnable action) {
      float over = this.fade("ph" + name, this.over(x, y, w, h) ? 1.0F : 0.0F, 16.0F);
      if (on) {
         Ui.slab(ctx, x, y, w, h, Ui.mix(Ui.LEDGE, Ui.LIGHT, over * 0.6F), Ui.LIGHT, Ui.TORCH);
      } else {
         ctx.fill(x, y, x + w, y + h, Ui.mix(Ui.WELL, Ui.LEDGE, over));
      }

      ctx.drawItem(icon, x + 3, y + 2);
      if (!on) {
         ctx.fill(x + 3, y + 2, x + 19, y + 18, Ui.mix(0x601B1C21, 0x001B1C21, over));
      }

      Ui.text(ctx, Ui.fit(name, on ? Ui.Font.BOLD : Ui.Font.TEXT, w - 25), on ? Ui.Font.BOLD : Ui.Font.TEXT, x + 22, y + 6, on ? Ui.BONE : Ui.ASH);
      this.hit(x, y, w, h, action);
   }

   /** Włącznik: lampa z redstone'u świeci, gdy coś jest włączone. */
   private void lamp(DrawContext ctx, int x, int y, float light) {
      if (light > 0.02F) {
         Ui.glow(ctx, x + 8, y + 8, 18, Math.round(light * 90.0F) << 24 | 0xFFB638);
      }

      Ui.block(ctx, "redstone_lamp", x, y, 0xFFB4B4B4);
      if (light > 0.02F) {
         Ui.block(ctx, "redstone_lamp_on", x, y, Math.round(light * 255.0F) << 24 | 0xFFFFFF);
      }
   }

   /** Wiersz ustawień. Bez set nie ma lampy. */
   private void row(DrawContext ctx, String label, String hint, boolean on, Consumer<Boolean> set, Control control) {
      int y = this.cy;
      int x = this.cx + (set == null ? 0 : 24);
      if (this.over(this.cx, y, this.cw, ROW_H)) {
         ctx.fill(this.cx - 5, y, this.cx + this.cw + 3, y + ROW_H, 0xFF2F3039);
      }

      if (set != null) {
         this.lamp(ctx, this.cx, y + 4, this.fade("l" + label, on ? 1.0F : 0.0F, 14.0F));
         this.hits.add(new Hit(this.cx - 5, y, this.cw + 8, ROW_H, () -> {
            this.sound(SoundEvents.BLOCK_LEVER_CLICK, on ? 0.5F : 0.6F);
            this.change(() -> set.accept(!on));
         }, null, null, true));
      }

      int room = this.cw - (x - this.cx) - (control == null ? 0 : 104);
      if (hint == null) {
         Ui.text(ctx, Ui.fit(label, Ui.Font.BOLD, room), Ui.Font.BOLD, x, y + 8, on ? Ui.BONE : Ui.ASH);
      } else {
         Ui.text(ctx, Ui.fit(label, Ui.Font.BOLD, room), Ui.Font.BOLD, x, y + 3, on ? Ui.BONE : Ui.ASH);
         Ui.text(ctx, Ui.fit(hint, Ui.Font.SMALL, room), Ui.Font.SMALL, x, y + 14, Ui.ASH);
      }

      if (control != null && on) {
         control.draw(ctx, this.cx + this.cw, y);
      }

      this.cy += ROW_H + 1;
   }

   private Control counter(int value, String unit, int min, int max, IntConsumer set) {
      return (ctx, right, y) -> this.steps(ctx, right, y, value, value + unit, min, max, set, true);
   }

   private void step(IntConsumer set, int value, int by, int min, int max) {
      int size = MinecraftClient.getInstance().isShiftPressed() ? 10 : 1;
      this.change(() -> set.accept(Math.clamp(value + by * size, min, max)));
   }

   /** Minus, wartość, plus. Działa też kółko myszy, a z Shiftem krok jest dziesięć razy większy. */
   private void steps(DrawContext ctx, int right, int y, int value, String text, int min, int max, IntConsumer set, boolean bright) {
      int w = 72;
      int x = right - w;
      int top = y + 3;
      Ui.well(ctx, x, top, w, 18);
      Ui.center(ctx, text, Ui.Font.PIXEL, x + w / 2, top + 5, bright ? Ui.BONE : Ui.ASH);
      this.hits.add(new Hit(x, top, w, 18, () -> {}, null, d -> this.step(set, value, d, min, max), true));
      for (int d = -1; d <= 1; d += 2) {
         int bx = d < 0 ? x : right - 16;
         int dir = d;
         boolean over = this.over(bx, top, 16, 18);
         Ui.slab(ctx, bx, top, 16, 18, over ? Ui.LIGHT : Ui.LEDGE, Ui.LIGHT, 0xFF202128);
         int color = over ? Ui.TORCH : Ui.BONE;
         ctx.fill(bx + 5, top + 8, bx + 11, top + 9, color);
         if (d > 0) {
            ctx.fill(bx + 8, top + 6, bx + 9, top + 11, color);
         }

         this.hits.add(new Hit(bx, top, 16, 18, () -> this.step(set, value, dir, min, max), null, b -> this.step(set, value, b, min, max), true));
      }
   }

   /** Suwak z liczbą nad gałką. Kółko myszy zmienia o jeden. */
   private Control slider(int value, int min, int max, String unit, IntConsumer set) {
      return (ctx, right, y) -> {
         int w = 96;
         int x = right - w;
         int span = w - 7;
         int at = Math.round((float)span * (value - min) / (max - min));
         Ui.right(ctx, value + unit, Ui.Font.PIXEL, right, y + 3, Ui.BONE);
         ctx.fill(x, y + 16, right, y + 20, Ui.WELL);
         ctx.fill(x, y + 16, x + at, y + 20, Ui.TORCH_DARK);
         boolean over = this.over(x - 2, y + 11, w + 4, 13);
         ctx.fill(x + at - 1, y + 12, x + at + 8, y + 24, Ui.EDGE);
         Ui.slab(ctx, x + at, y + 13, 7, 10, over ? 0xFFFFD583 : Ui.TORCH, 0xFFFFD583, Ui.TORCH_DARK);
         DoubleConsumer pull = mx -> {
            int v = Math.clamp(min + Math.round((mx - x - 3) * (max - min) / span), min, max);
            this.change(() -> set.accept(v));
         };
         this.hits.add(new Hit(x - 2, y + 9, w + 4, 16, null, pull, d -> this.step(set, value, d, min, max), true));
      };
   }

   /** Dziesięć serc albo udek z gry. Kliknięcie w serce ustawia próg na nim, a połówki liczą się osobno. */
   private Control pips(String full, String half, String empty, int value, int min, int max, IntConsumer set) {
      return (ctx, right, y) -> {
         int x = right - 100;
         int under = this.over(x, y + 5, 100, 15) ? Math.clamp((this.mouseX - x) / 5 + 1, min, max) : -1;
         for (int i = 0; i < 10; i++) {
            Ui.vanilla(ctx, empty, x + i * 10, y + 8, 9, 9, -1);
            int shown = under > 0 ? under : value;
            int color = under > 0 && under != value ? 0xB0FFFFFF : -1;
            if (shown >= i * 2 + 2) {
               Ui.vanilla(ctx, full, x + i * 10, y + 8, 9, 9, color);
            } else if (shown == i * 2 + 1) {
               Ui.vanilla(ctx, half, x + i * 10, y + 8, 9, 9, color);
            }
         }

         DoubleConsumer pull = mx -> this.change(() -> set.accept(Math.clamp((int)Math.floor((mx - x) / 5.0) + 1, min, max)));
         this.hits.add(new Hit(x, y + 5, 100, 15, null, pull, d -> this.step(set, value, d, min, max), true));
      };
   }

   private void segments(DrawContext ctx, int x, int w, String[] names, int now, IntConsumer pick) {
      int h = 18;
      Ui.well(ctx, x, this.cy, w, h);
      int at = x;
      int extra = w;
      for (String n : names) {
         extra -= Ui.width(n, Ui.Font.BOLD);
      }

      for (int i = 0; i < names.length; i++) {
         int each = i == names.length - 1 ? x + w - at : Ui.width(names[i], Ui.Font.BOLD) + extra / names.length;
         boolean on = i == now;
         if (on) {
            Ui.slab(ctx, at, this.cy, each, h, Ui.LEDGE, Ui.LIGHT, Ui.TORCH);
         }

         boolean over = this.over(at, this.cy, each, h);
         Ui.center(ctx, Ui.fit(names[i], on ? Ui.Font.BOLD : Ui.Font.TEXT, each - 2), on ? Ui.Font.BOLD : Ui.Font.TEXT, at + each / 2, this.cy + 4, on || over ? Ui.BONE : Ui.ASH);
         int index = i;
         this.hit(at, this.cy, each, h, () -> pick.accept(index));
         at += each;
      }
   }

   private void input(DrawContext ctx, String id, int x, int y, int w) {
      TextFieldWidget f = this.fields.get(id);
      Ui.well(ctx, x, y, w, 19);
      if (f.isFocused()) {
         ctx.fill(x, y + 17, x + w, y + 19, Ui.TORCH);
      }

      f.setX(x + 6);
      f.setY(y + 6);
      f.setWidth(w - 12);
      f.setVisible(y + 19 > this.viewTop && y < this.viewBottom);
      f.render(ctx, this.mouseX, this.mouseY, 0.0F);
   }

   // ---- mysz i klawiatura ----

   private boolean over(int x, int y, int w, int h) {
      return this.mouseX >= x && this.mouseY >= y && this.mouseX < x + w && this.mouseY < y + h && (!this.inside || this.inContent(this.mouseX, this.mouseY));
   }

   private void hit(int x, int y, int w, int h, Runnable action) {
      this.hits.add(new Hit(x, y, w, h, action, null, null, this.inside));
   }

   private boolean inContent(double mx, double my) {
      return mx >= this.bodyX && my >= this.viewTop && my < this.viewBottom;
   }

   /** To, co narysowane później, leży na wierzchu. Schowane pod ramą się nie klika. */
   private Hit under(double mx, double my) {
      for (int i = this.hits.size() - 1; i >= 0; i--) {
         Hit h = this.hits.get(i);
         if ((h.press != null || h.drag != null) && h.has(mx, my) && (!h.content || this.inContent(mx, my))) {
            return h;
         }
      }

      return null;
   }

   private void sound(SoundEvent sound, float pitch) {
      this.client.getSoundManager().play(PositionedSoundInstance.ui(sound, pitch, 0.25F));
   }

   @Override
   public boolean mouseClicked(Click click, boolean doubled) {
      if (super.mouseClicked(click, doubled)) {
         return true;
      }

      this.setFocused(null);
      Hit h = this.under(click.x(), click.y());
      if (h == null || click.button() != GLFW.GLFW_MOUSE_BUTTON_LEFT) {
         return false;
      }

      this.mouseX = (int)click.x();
      this.mouseY = (int)click.y();
      this.sound(SoundEvents.UI_BUTTON_CLICK.value(), 1.0F);
      if (h.drag != null) {
         this.dragX = h.drag;
         h.drag.accept(click.x());
      } else {
         h.press.run();
      }

      return true;
   }

   @Override
   public boolean mouseDragged(Click click, double dx, double dy) {
      if (this.dragLevel) {
         this.pickLevel(click.y());
         return true;
      } else if (this.dragX != null) {
         this.dragX.accept(click.x());
         return true;
      } else {
         return super.mouseDragged(click, dx, dy);
      }
   }

   @Override
   public boolean mouseReleased(Click click) {
      this.dragLevel = false;
      this.dragX = null;
      return super.mouseReleased(click);
   }

   @Override
   public boolean mouseScrolled(double mx, double my, double sideways, double amount) {
      long now = System.currentTimeMillis();
      // Podczas przewijania strony suwak, który wjedzie pod myszkę, nie może zmienić ustawienia.
      boolean paging = now - this.pagedAt < 700L;
      for (int i = this.hits.size() - 1; i >= 0; i--) {
         Hit h = this.hits.get(i);
         if (h.wheel != null && h.has(mx, my) && !(paging && h.content) && (!h.content || this.inContent(mx, my))) {
            h.wheel.accept(amount > 0.0 ? 1 : -1);
            return true;
         }
      }

      this.pagedAt = now;
      this.scrollTo = Math.clamp(this.scrollTo - (float)amount * 27.0F, 0.0F, (float)this.maxScroll);
      return true;
   }

   @Override
   public boolean keyPressed(KeyInput input) {
      if (this.getFocused() instanceof TextFieldWidget typing) {
         if (input.key() == GLFW.GLFW_KEY_ENTER || input.key() == GLFW.GLFW_KEY_KP_ENTER) {
            if (typing == this.fields.get("block") && !this.found.isEmpty()) {
               Block first = this.found.getFirst();
               this.change(() -> this.cfg.addCustomBlock(Registries.BLOCK.getId(first).toString()));
               typing.setText("");
            } else {
               this.setFocused(null);
            }

            return true;
         }

         return super.keyPressed(input);
      }

      int number = input.key() - GLFW.GLFW_KEY_1;
      if (number >= 0 && number < Tab.values().length) {
         this.open(Tab.values()[number]);
         return true;
      } else if (AutoMinerClient.isGuiKey(input)) {
         this.close();
         return true;
      } else {
         return super.keyPressed(input);
      }
   }

   private float fade(String id, float target, float speed) {
      return this.fades.merge(id, target, (now, t) -> Math.abs(t - now) < 0.005F ? t : now + (t - now) * (1.0F - (float)Math.exp(-this.frame * speed)));
   }

   private boolean nether() {
      return this.client != null && this.client.world != null && this.client.world.getRegistryKey() == World.NETHER;
   }
}
