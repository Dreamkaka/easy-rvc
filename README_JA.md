<p align="center">
  <img src="assets/icon.png" width="96" height="96" alt="Easy-RVC Icon" />
</p>

<h1 align="center">Easy-RVC</h1>

<p align="center">
  <a href="./README.md">简体中文</a> · <a href="./README_EN.md">English</a> · <b>日本語</b>
</p>

ネイティブ **Rust + GPUI** デスクトップ UI と、徹底的に最適化した **RVC リアルタイム GPU 推論エンジン** を組み合わせた超軽量ボイスチェンジャー＆サウンドパッドです。ブラウザエンジン不要で高速起動し、省 VRAM・低遅延・かんたん導入を実現しています。

![Easy-RVC メイン画面](docs/screenshots/home-light.png)

---

## 主な機能

- **ネイティブ Rust + GPUI・日/英/中 3 言語自動対応・14 種のスタジオテーマ**：
  - 並列初期化とメモリキャッシュにより瞬時に起動し、トレイ格納時のアイドル負荷はほぼゼロ。
  - アプリ本体・Windows インストーラーともに OS 言語に合わせて日本語／英語／簡体字中国語を自動判定（インストール先フォルダも自由選択可能）。
- **フル GPU リアルタイム推論・省 VRAM・高速モデル切替**：
  - **純粋 PyTorch 製 INT8 + Fused-QKV HuBERT**：重い `transformers` 依存を排除し、コールドインポートを **140 倍以上** 高速化。標準 RVC v1/v2 の `.pth` / `.index` モデルに 100% 互換。
  - **GPU 常駐 INT8 `.index` 検索 ＋ 共有 CUDA / HIP Graph プール**：音色類似度（Index）を有効にしたまま全行程を GPU グラフ上で実行し、VRAM 消費を **約 204 MB 削減**（標準プリセットで約 850 MB 増分、定常推論 **約 12–15 ms**）。
  - **モデル切替を 3〜5 倍高速化＆停止時 VRAM ゼロ残留**：音声モデルの切替中は HuBERT と F0 予測器を GPU キャッシュで再利用し、停止ボタンを押すと即座に全 VRAM を解放します。
  - **FCPE**（低遅延通話向け）と **RMVPE**（歌唱向け）、`160ms / 280ms / 440ms` の 3 段階遅延プリセット、`mmap` 高速ロード、Pinned Memory DMA、NVIDIA TF32 + cuDNN Benchmark に対応。
- **`.zip` / `.pth` ドラッグ＆ドロップ導入・お気に入りピン留め・モデル別記憶**：
  - `.pth` / `.index` / `.zip` モデルアーカイブやフォルダをウィンドウへ直接ドロップするだけで自動展開・インポート（元のモデルファイル名はそのまま保持します）。
  - よく使う音声モデルをお気に入り登録して先頭に固定でき、**ピッチ（音程）** と **Index 類似度** をモデルごとに自動記憶します。
- **CUDA / AMD ROCm 7 自動検出・ドライバ不要のローカル試聴・ワンクリック診断**：
  - ローカルの `uv` / Conda / Python 環境と VB-CABLE ドライバを自動検出し、未導入の場合はワンクリックでセットアップ可能。
  - VB-CABLE 導入前でも **「ローカル試聴（ドライバ不要）」** でヘッドホンからすぐに声質とピッチを確認できます。
  - GPU・ランタイム・オーディオ機器・最新ログをまとめる **「診断情報をコピー」** と、バックグラウンドでの新バージョン通知に対応。
- **内蔵サウンドパッド ＋ アプリ音声キャプチャ ＋ クリップ別音量＆フェードアウト**：
  - WAV / MP3 / FLAC / OGG / M4A 効果音や任意のアプリ音声をスピーカー／仮想マイクへ自在に出力。クリップごとの音量設定（`50%–200%`）、停止時の 35 ms スムーズフェードアウト、カスタムグローバルショートカットに対応。

---

## 対応 GPU

| GPU | 自動選択バックエンド |
| :--- | :--- |
| **NVIDIA RTX 20 / 30 / 40 / 50、GTX 16** | PyTorch CUDA 12.8 (`cu128`) |
| **NVIDIA GTX 10 / 9、MX（旧世代）** | PyTorch 2.7.1 + CUDA 12.6 (`cu126`) |
| **AMD RX 9000 (RDNA 4) / RX 7000 (RDNA 3) / Ryzen AI Max (RDNA 3.5)** | Windows ネイティブ AMD ROCm 7 |
| **内蔵 GPU / GPU なし** | ローカルサウンドパッド試聴・マイクテストはそのまま利用可能 |

---

## クイックスタート

1. [Releases](https://github.com/lumia1998/easy-rvc/releases) から `Easy-RVC-Setup-<version>.exe` をダウンロードしてインストールします。
2. 初回起動時にローカルの CUDA / ROCm PyTorch と VB-CABLE を自動チェックします（未導入時はガイドからワンクリック導入）。
3. `.pth` または `.zip` の RVC 音声モデルをウィンドウへドラッグ＆ドロップ（または「インポート」をクリック）。
4. モデルを選んで **リアルタイム変声を開始**（`Ctrl+Alt+M`）を押すだけ！ドライバ未導入時は **ローカル試聴（ドライバ不要）** で先にヘッドホン試聴もできます。

---

## ソースからのビルド

```powershell
$fxc = (Get-ChildItem 'C:\Program Files (x86)\Windows Kits\10\bin' -Recurse -Filter fxc.exe | Where-Object { $_.FullName -match '\\x64\\' } | Select-Object -Last 1).DirectoryName
$env:PATH = "$fxc;$env:USERPROFILE\.cargo\bin;$env:PATH"

cargo test
cargo build --release
.\scripts\build_installer.ps1
```

## 謝辞とライセンス

Rust [GPUI](https://www.gpui.rs/) および最適化版 [Applio / RVC](https://github.com/IAHispano/Applio) をベースに開発されています。詳細は [THIRD_PARTY_NOTICES.md](./THIRD_PARTY_NOTICES.md) をご覧ください。
