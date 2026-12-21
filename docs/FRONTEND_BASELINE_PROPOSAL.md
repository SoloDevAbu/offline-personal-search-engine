# Feature-complete frontend proposal awaiting owner review

**Decision pending. The existing comparison fails.** Keep the reviewed baseline and comparison scripts unchanged. Consider the following frontend-only reference after native acceptance. No other metrics would be rebased.

| Measurement                                 |        Raw bytes |
| ------------------------------------------- | ---------------: |
| Original reviewed frontend                  |          197,652 |
| Largest whole-byte total at +5%             |          207,534 |
| Current and proposed feature-complete total |          216,486 |
| Change from original                        | +18,834 (+9.53%) |
| Excess above current comparison limit       |            8,952 |
| Gap to the strict 300,000-byte ceiling      |           83,514 |

The optimized Linux build contains 209,555 bytes of JS, 6,518 CSS and 413 HTML. All emitted files count. Phase 1.2 retains the Phase 1.1 production output. The dependency tree has one React version shared with React DOM and a single scheduler. The previous source map attributed about 192 KB to those libraries, 12.4 KB to the main UI components and 2.4 KB to icons. The original reference predates the working index, interactive search and filters, keyboard navigation, virtual results, inspector, file actions, settings, progress and error states. These are approximate component sizes, not an exact differential attribution.

The new release inspection checks probe separation. The prior preload and icon/style reductions remain in place. No new duplication justified another minifier experiment. Keep accessibility, controls and error handling. Changing the reference does not reduce parse work, improve startup or resolve WebView memory use. Check cold and warm launch and interaction traces independently on each platform.

If explicitly approved in a separate review, keep the same full-output measurement and 5% comparison (227,310 whole bytes on this proposal), along with the stricter applicable absolute gate. Retain the original evidence. Windows and Apple measurements each need their own matched hardware and method review.
