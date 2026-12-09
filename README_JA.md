<p align="center">
  <img src="assets/icon.png" width="96" height="96" alt="Easy-RVC Icon" />
</p>

<h1 align="center">Easy-RVC</h1>

<p align="center">
  <a href="./README.md">简体中文</a> · <a href="./README_EN.md">English</a> · <b>日本語</b>
</p>

<p align="center">
  ネイティブ <b>Rust + GPUI</b> デスクトップ UI と徹底最適化した <b>RVC リアルタイム GPU 推論エンジン</b> を組み合わせた超軽量ボイスチェンジャー＆サウンドパッド。<br/>
  ブラウザエンジン不要 · NVIDIA / AMD GPU 自動セットアップ · 高速コールドスタート · 省 VRAM · 日/英/中 3 言語対応
</p>

![Easy-RVC メイン画面（ライト・テラコッタ）](docs/screenshots/home-light.png)

---

## 主な機能

- **ネイティブ Rust + GPUI・日/英/中 3 言語自動対応・14 種のスタジオテーマ**：
  - 並列初期化とメモリキャッシュにより瞬時に起動し、タスクトレイ収納時のアイドル負荷はほぼゼロ。
  - アプリ本体・Windows インストーラーともに OS 言語に合わせて **日本語 / English / 简体中文** を自動判定し、WCAG AA 準拠の **7 配色 × ライト / ダーク / システム連動** を搭載。
- **フル GPU リアルタイム推論・高速コールドスタート・省 VRAM**：
  - **純粋 PyTorch 製 INT8 + Fused-QKV HuBERT**：重い `transformers` 依存を排除しコールドインポートを **140 倍以上** 高速化。標準 **RVC v1（第 9 層特徴）** および **RVC v2（第 12 層特徴）** の `.pth` / `.index` に完全互換。
  - **AMD ROCm 7 コールドスタート高速化**：MIOpen 探索をバイパスして rocBLAS で高速実行し、FCPE / Phase Vocoder の `rocFFT` コンパイルを事前計算 DFT/IDFT 行列積へ置換。RX 9070 での初回ウォームアップを約 40 秒から **約 8 秒** まで短縮。
  - **GPU 常駐 INT8 `.index` 検索 ＋ 統合 CUDA/HIP Graph ＋ 反射パディング高精度リサンプリング**：32k/40k → 48k 変換を含め全行程を単一グラフで実行（VRAM 増分約 830 MB、定常遅延約 12–25 ms）。モデル切替はキャッシュ再利用で高速化し、停止時は VRAM を完全解放。
- **ドラッグ＆ドロップ導入・お気に入りピン留め・モデル別設定記憶**：
  - `.pth` / `.index` / `.zip` アーカイブやフォルダをウィンドウへドロップするだけで自動展開・インポート（元のファイル名はそのまま保持）。
  - 星マーク `☆` でお気に入りを先頭に固定でき、**ピッチ（音程）** と **Index 類似度** をモデルごとに自動記憶。
- **SteamVR 連動スマートマイク選択・ワンクリック仮想マイク切替・ドライバ不要試聴**：
  - 遠隔操作・ループバック系ダミーデバイスを常時除外しつつ、**SteamVR 非起動時**は待機中 VR ドライバの優先度を下げてデスクトップ側ヘッドセットマイクを優先。**SteamVR 起動中（`vrserver.exe` 検出時）**は Quest（Virtual Desktop）・Pico Connect・Oculus・ALVR 等の VR ヘッドセット既定マイク＆モニター出力へ自動追従します（設定画面で任意のマイクを手動固定することも可能）。
  - 変声開始時に Windows 既定マイクを VB-CABLE へ自動切替し、停止・終了・クラッシュ復帰時に元のマイクへ自動復元。VB-CABLE 未導入でも **「ローカル試聴（ドライバ不要）」** でヘッドホン確認が可能。
- **内蔵サウンドパッド ＋ アプリ音声キャプチャ ＋ レート制限フリー自動更新**：
  - WAV / MP3 / FLAC / OGG / M4A 効果音や任意のアプリ音声を「スピーカーとマイク / スピーカーのみ / マイクのみ」へ出力。クリップ別音量（`50%–200%`）、停止時 35ms フェードアウト、カスタムショートカット対応。
  - GitHub API の 60 回/時制限を受けない `releases/latest` 302 リダイレクト方式の更新チェック ＋ SHA-256 検証アップデータ、ワンクリック **診断情報コピー** 搭載。

---

## 画面プレビュー

### 1. リアルタイム変声 & スタジオテーマ

| ダーク・コバルト（Cobalt） | ダーク・セージ（Sage） |
| :---: | :---: |
| ![ダークコバルト](docs/screenshots/home-dark-cobalt.png) | ![ダークセージ](docs/screenshots/home-dark-sage.png) |

| 初回ガイド・ドラッグ＆ドロップ導入 | サウンドパッド & アプリ音声キャプチャ |
| :---: | :---: |
| ![初回ガイド](docs/screenshots/setup-wizard.png) | ![サウンドパッド](docs/screenshots/soundpad.png) |

### 2. 設定画面一覧

| モデル・効果音フォルダ | GPU ランタイム & ワンクリック診断 |
| :---: | :---: |
| ![フォルダ設定](docs/screenshots/settings-folders.png) | ![ランタイム設定](docs/screenshots/settings-runtime.png) |

| 音声アルゴリズム・遅延プリセット・Index | マイク選択 & VB-CABLE ルーティング |
| :---: | :---: |
| ![アルゴリズムと遅延](docs/screenshots/settings-engine.png) | ![マイク設定](docs/screenshots/settings-microphone.png) |

| グローバルショートカット設定 | 外観テーマ・ダークモード・3 言語切替 |
| :---: | :---: |
| ![ショートカット設定](docs/screenshots/settings-hotkeys.png) | ![外観設定](docs/screenshots/settings-appearance.png) |

---

## 対応 GPU

| GPU | 自動選択バックエンド |
| :--- | :--- |
| **NVIDIA RTX 20 / 30 / 40 / 50、GTX 16** | PyTorch CUDA 12.8 (`cu128`) |
| **NVIDIA GTX 10 / 9、MX（旧世代）** | PyTorch 2.7.1 + CUDA 12.6 (`cu126`) |
| **AMD RX 9000 (RDNA 4) / RX 7000 (RDNA 3) / Ryzen AI Max (RDNA 3.5)** | Windows ネイティブ AMD ROCm 7 |
| **内蔵 GPU / GPU なし** | ローカルサウンドパッド試聴・マイクテストはそのまま利用可能 |

---

## 使い方ガイド

1. **インストールと初回セットアップ**：
   - [Releases](https://github.com/lumia1998/easy-rvc/releases) から `Easy-RVC-Setup-<version>.exe` をダウンロードしてインストールします。
   - 初回起動時にローカルの CUDA / ROCm PyTorch（`uv` / Conda / システム Python）と VB-CABLE を自動検出し、未導入時はワンクリックで導入できます。
2. **音声モデルの追加**：
   - `.pth` / `.index` / `.zip` またはモデルフォルダをウィンドウへドラッグ＆ドロップ（または **+ インポート**）すると自動展開されます。
   - カード右上の `☆` でお気に入りピン留めができます。
3. **リアルタイム変声とモニター・ノイズゲート**：
   - 音声モデルを選んで **リアルタイム変声を開始**（`Ctrl+Alt+M`）をクリックし、自分の声を確認したい場合は **変声モニター** をオンにします。
   - **ピッチ目安**（モデル別自動保存）：男性→女性 `+10`〜`+12` st、女性→男性 `-10`〜`-12` st、同性 `0` st 前後。
   - **ノイズゲート（VAD）**：環境音の少し右側に赤線を合わせると、無音時のノイズ混入と無駄な GPU 推論を防げます。
   - 多くのゲーム・通話アプリは既定マイク変更に自動追従します。固定入力のアプリ（Discord / OBS 等）では入力デバイスに `Easy-RVC 仮想マイク (VB-Audio Virtual Cable)` または `CABLE Output` を指定してください。
4. **アルゴリズムと遅延設定**（**設定 → エンジン**）：
   - 低遅延通話には **FCPE**、歌唱には **RMVPE** がおすすめ。間隔プリセットは `160ms`（最速）/ `280ms`（標準）/ `440ms`（高品質）から選べます。
5. **サウンドパッド・ショートカット・トレイ操作**：
   - 効果音フォルダへ音声ファイルを入れるだけで自動認識し、`...` からクリップ別音量（`50%–200%`）を調整可能。実行中アプリの音声キャプチャにも対応します。
   - トレイアイコンを**左クリックまたはダブルクリック**でメイン画面を再表示、**右クリック**で変声の切替や終了（元マイクへ自動復元）ができます。

---

## ソースからのビルドとテスト

```powershell
$sdk = (Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Recurse -Filter fxc.exe | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -Last 1).DirectoryName
$env:PATH = "$sdk;$env:USERPROFILE\.cargo\bin;$env:PATH"

cargo test --locked
cargo build --release --locked

$env:PYTHONPATH = "engine"
.\engine\.venv\Scripts\python.exe -m unittest discover -s engine\tests -v

.\scripts\build_installer.ps1
```

## 謝辞とライセンス

Rust [GPUI](https://www.gpui.rs/) および最適化版 [Applio / RVC](https://github.com/IAHispano/Applio) をベースに開発されています。詳細は [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md) をご覧ください。

---

## ライセンス

本プロジェクトは [MIT License](./LICENSE) の下で公開されています。
