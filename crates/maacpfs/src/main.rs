fn main() -> anyhow::Result<std::process::ExitCode> {
    maacpfs::platform::keep_image_to_ourselves();
    maacpfs::cli::main()
}
