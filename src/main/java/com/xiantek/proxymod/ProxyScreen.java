package com.xiantek.proxymod;

import net.minecraft.ChatFormatting;
import net.minecraft.client.gui.GuiGraphics;
import net.minecraft.client.gui.components.Button;
import net.minecraft.client.gui.components.EditBox;
import net.minecraft.client.gui.screens.Screen;
import net.minecraft.network.chat.CommonComponents;
import net.minecraft.network.chat.Component;
import net.minecraft.network.chat.Style;
import net.minecraft.util.FormattedCharSequence;

public final class ProxyScreen extends Screen {
    private static final int WIDTH = 240;
    private static final int LABEL_COLOR = 0xFFA0A0A0;
    private static final int TEXT_COLOR = 0xFFFFFFFF;

    private final Screen parent;

    private boolean enabled;
    private ProxyType type;
    private String address;
    private String username;
    private String password;
    private Component status = Component.empty();
    /** Identifies the running test, so that a stale result is never shown for changed settings. */
    private int testId;
    /** Settings whose proxy did not respond; pressing Done again saves them regardless. */
    private ProxyConfig unreachable;

    private Button enabledButton;
    private Button typeButton;
    private EditBox addressBox;
    private EditBox usernameBox;
    private EditBox passwordBox;

    public ProxyScreen(Screen parent) {
        super(Texts.of("Proxy settings", "Ustawienia proxy"));
        this.parent = parent;
        ProxyConfig config = ProxyMod.config();
        // With nothing configured yet, typing a proxy and pressing Done should simply turn it on.
        this.enabled = config.enabled() || config.host().isEmpty();
        this.type = config.type();
        this.address = config.address();
        this.username = config.username();
        this.password = config.password();
    }

    private int left() {
        return (width - WIDTH) / 2;
    }

    private int top() {
        return Math.max(4, height / 2 - 108);
    }

    @Override
    protected void init() {
        int x = left();
        int y = top();
        int half = (WIDTH - 4) / 2;

        enabledButton = addRenderableWidget(Button.builder(enabledText(), button -> {
            enabled = !enabled;
            button.setMessage(enabledText());
            settingsChanged();
        }).bounds(x, y + 16, half, 20).build());
        typeButton = addRenderableWidget(Button.builder(typeText(), button -> {
            setType(type.next());
            settingsChanged();
        }).bounds(x + half + 4, y + 16, half, 20).build());

        addressBox = field(y + 52, 512, address, Texts.of("Proxy address", "Adres proxy"));
        addressBox.setHint(Component.literal("host:port").withStyle(ChatFormatting.DARK_GRAY));
        addressBox.setResponder(value -> {
            address = value;
            settingsChanged();
        });
        usernameBox = field(y + 88, 255, username, Texts.of("Username", "Login"));
        usernameBox.setResponder(value -> {
            username = value;
            settingsChanged();
        });
        passwordBox = field(y + 124, 255, password, Texts.of("Password", "Hasło"));
        passwordBox.addFormatter((text, offset) ->
                FormattedCharSequence.forward("*".repeat(text.length()), Style.EMPTY));
        passwordBox.setResponder(value -> {
            password = value;
            settingsChanged();
        });

        addRenderableWidget(Button.builder(Texts.of("Test proxy", "Testuj proxy"), button -> test())
                .bounds(x, y + 164, WIDTH, 20).build());
        addRenderableWidget(Button.builder(CommonComponents.GUI_DONE, button -> done())
                .bounds(x, y + 188, half, 20).build());
        addRenderableWidget(Button.builder(CommonComponents.GUI_CANCEL, button -> onClose())
                .bounds(x + half + 4, y + 188, half, 20).build());
    }

    @Override
    protected void setInitialFocus() {
        setInitialFocus(addressBox);
    }

    private EditBox field(int y, int maxLength, String value, Component label) {
        EditBox box = new EditBox(font, left(), y, WIDTH, 20, label);
        box.setMaxLength(maxLength);
        box.setValue(value);
        return addRenderableWidget(box);
    }

    private Component enabledText() {
        return enabled ? Texts.of("Proxy: ON", "Proxy: WŁ.") : Texts.of("Proxy: OFF", "Proxy: WYŁ.");
    }

    private Component typeText() {
        return Texts.of("Type: ", "Typ: ").append(type.name());
    }

    private void setType(ProxyType newType) {
        type = newType;
        typeButton.setMessage(typeText());
    }

    private void settingsChanged() {
        testId++;
        status = Component.empty();
    }

    /** Reads the fields, or returns null and shows an error when the address is unusable. */
    private ProxyConfig readFields() {
        ProxyAddress parsed;
        try {
            parsed = ProxyAddress.parse(address);
        } catch (IllegalArgumentException e) {
            status = Texts.of("Invalid address, use host:port", "Zły adres, wpisz host:port")
                    .withStyle(ChatFormatting.RED);
            return null;
        }
        // Spread a pasted "socks5://user:pass@host:port" over the individual fields.
        if (parsed.type() != null) {
            setType(parsed.type());
        }
        if (parsed.username() != null) {
            usernameBox.setValue(parsed.username());
            passwordBox.setValue(parsed.password());
        }
        ProxyConfig config = new ProxyConfig(enabled, type, parsed.host(), parsed.port(), username.trim(), password);
        addressBox.setValue(config.address());
        return config;
    }

    private void test() {
        ProxyConfig config = readFields();
        if (config == null) {
            return;
        }
        int id = ++testId;
        status = Texts.of("Testing...", "Testowanie...").withStyle(ChatFormatting.YELLOW);
        ProxyTester.test(config).whenComplete((result, error) -> minecraft.execute(() -> {
            if (id != testId) {
                return;
            }
            if (error == null) {
                setType(result.type());
                status = Texts.of("Works! Your IP: ", "Działa! Twoje IP: ")
                        .append(result.ip() + " (" + result.millis() + " ms)")
                        .withStyle(ChatFormatting.GREEN);
            } else {
                ProxyMod.LOGGER.warn("Proxy test failed", error);
                status = Texts.of(ProxyFailure.of(error)).withStyle(ChatFormatting.RED);
            }
        }));
    }

    private void done() {
        if (address.isBlank()) {
            ProxyMod.setConfig(ProxyConfig.EMPTY);
            onClose();
            return;
        }
        ProxyConfig config = readFields();
        if (config == null) {
            return;
        }
        if (!config.enabled() || config.equals(ProxyMod.config()) || config.equals(unreachable)) {
            save(config);
            return;
        }
        int id = ++testId;
        status = Texts.of("Checking the proxy...", "Sprawdzanie proxy...").withStyle(ChatFormatting.YELLOW);
        ProxyProbe.detect(config).whenComplete((detected, error) -> minecraft.execute(() -> {
            if (id != testId) {
                return;
            }
            if (error == null) {
                save(config.withType(detected));
            } else {
                unreachable = config;
                status = Texts.of("Proxy unreachable. Press Done again to save anyway",
                        "Proxy nie odpowiada. Kliknij Gotowe, by i tak zapisać").withStyle(ChatFormatting.RED);
            }
        }));
    }

    private void save(ProxyConfig config) {
        ProxyMod.setConfig(config);
        onClose();
    }

    @Override
    public void onClose() {
        testId++;
        minecraft.setScreen(parent);
    }

    @Override
    public void render(GuiGraphics graphics, int mouseX, int mouseY, float delta) {
        super.render(graphics, mouseX, mouseY, delta);
        int x = left();
        int y = top();
        graphics.drawCenteredString(font, title, width / 2, y, TEXT_COLOR);
        graphics.drawString(font, addressBox.getMessage(), x, y + 41, LABEL_COLOR);
        graphics.drawString(font, optional(usernameBox), x, y + 77, LABEL_COLOR);
        graphics.drawString(font, optional(passwordBox), x, y + 113, LABEL_COLOR);
        graphics.drawCenteredString(font, status, width / 2, y + 150, TEXT_COLOR);
    }

    private static Component optional(EditBox box) {
        return box.getMessage().copy().append(Texts.of(" (optional)", " (opcjonalnie)"));
    }
}
